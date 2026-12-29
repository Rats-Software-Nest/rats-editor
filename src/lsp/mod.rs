//! Cliente de servidores de linguagem (Frente N, parte 1: diagnósticos).
//!
//! O editor inicia um servidor por linguagem (rust-analyzer, pyright…) quando
//! um arquivo dela é aberto num projeto, no modo que tem a ferramenta de
//! diagnósticos, e só depois de o usuário autorizar aquela execução
//! (`security.external-processes`). Os documentos abertos são sincronizados
//! com o servidor (texto inteiro a cada revisão) e os diagnósticos que ele
//! publica ficam guardados por caminho.

pub mod client;
pub mod diagnostics;
pub mod protocol;
pub mod servers;
pub mod uri;

use client::{Connection, Event, Waker};
use diagnostics::{Diagnostic, Encoding};
use protocol::Incoming;
use rte_core::{
    app::{DocumentId, store::FileStamp},
    config::Permission,
    security::{Authorization, AuthorizationId, Authorizer, ExternalOperation, OperationKind},
};
use rte_text::Buffer;
use serde_json::{Value, json};
use servers::ServerSpec;
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Quanto esperar a resposta de `shutdown`.
pub const SHUTDOWN_WAIT: Duration = Duration::from_secs(1);
/// Quanto esperar um servidor sair sozinho depois de `exit`.
pub const EXIT_GRACE: Duration = Duration::from_millis(500);

/// Fluxos de um servidor iniciado.
pub struct Launched {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub child: Option<Child>,
}

/// Inicia o processo de um servidor. Os testes trocam por um servidor
/// simulado.
pub trait Launcher {
    fn launch(&self, spec: &ServerSpec, program: &Path, root: &Path) -> io::Result<Launched>;
}

/// Inicia o programa com stdin e stdout ligados ao editor. A saída de erro
/// é descartada: ela pode trazer caminhos e trechos do projeto.
pub struct ProcessLauncher;

impl Launcher for ProcessLauncher {
    fn launch(&self, spec: &ServerSpec, program: &Path, root: &Path) -> io::Result<Launched> {
        let mut child = Command::new(program)
            .args(spec.args)
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (Some(writer), Some(reader)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            return Err(io::Error::other("servidor sem stdin ou stdout"));
        };
        Ok(Launched {
            reader: Box::new(reader),
            writer: Box::new(writer),
            child: Some(child),
        })
    }
}

/// Documento aberto no editor, como o cliente o vê.
pub struct OpenDocument<'a> {
    pub id: DocumentId,
    pub path: &'a Path,
    pub revision: u64,
    pub stamp: Option<FileStamp>,
    pub buffer: &'a Buffer,
}

/// Pedido de autorização que a interface precisa mostrar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartRequest {
    pub id: AuthorizationId,
    pub server: &'static str,
    pub program: PathBuf,
}

/// O que mudou numa sincronização.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Sync {
    /// Novo pedido de autorização para mostrar.
    pub ask: Option<StartRequest>,
    /// Avisos para a barra (servidor encerrou, não instalado…).
    pub notices: Vec<String>,
    /// Diagnósticos ou estado dos servidores mudaram: redesenhar.
    pub changed: bool,
    /// Respostas a pedidos do usuário (hover, definição).
    pub answers: Vec<Answer>,
}

/// Resposta a um pedido feito pelo usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Documentação do símbolo; `None` quando o servidor não tem nada.
    Hover {
        document: DocumentId,
        revision: u64,
        /// Byte do cursor quando o pedido foi feito.
        byte: usize,
        text: Option<String>,
    },
    Definition {
        document: DocumentId,
        revision: u64,
        byte: usize,
        targets: Vec<Target>,
    },
    /// O servidor recusou o pedido.
    Failed { what: &'static str },
}

/// Lugar no código apontado pelo servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub start: diagnostics::LspPosition,
    pub end: diagnostics::LspPosition,
    pub encoding: Encoding,
}

/// Tipo de pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    Hover,
    Definition,
}

impl Query {
    fn method(self) -> &'static str {
        match self {
            Self::Hover => "textDocument/hover",
            Self::Definition => "textDocument/definition",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Hover => "a documentação",
            Self::Definition => "a definição",
        }
    }
}

/// Pedido aguardando resposta.
#[derive(Debug, Clone, Copy)]
struct Pending {
    query: Query,
    document: DocumentId,
    revision: u64,
    byte: usize,
}

/// Contexto de uma sincronização.
pub struct Context<'a> {
    pub root: Option<&'a Path>,
    /// O modo atual tem a ferramenta de diagnósticos.
    pub may_start: bool,
    /// Nenhum diálogo aberto: dá para pedir autorização agora.
    pub may_ask: bool,
    pub documents: Vec<OpenDocument<'a>>,
}

/// Servidores e diagnósticos do editor.
pub struct Lsp {
    launcher: Option<Box<dyn Launcher>>,
    waker: Waker,
    authorizer: Authorizer,
    servers: HashMap<&'static str, Server>,
    asked: HashMap<AuthorizationId, (&'static ServerSpec, PathBuf)>,
    /// Servidores que não serão pedidos de novo nesta sessão.
    declined: HashSet<&'static str>,
    diagnostics: HashMap<PathBuf, Published>,
    find_program: fn(&str) -> Option<PathBuf>,
}

/// Diagnósticos de um arquivo e quem os mandou.
#[derive(Debug, Clone)]
pub struct Published {
    pub server: &'static str,
    pub encoding: Encoding,
    pub items: Vec<Diagnostic>,
}

impl Default for Lsp {
    fn default() -> Self {
        Self::disabled()
    }
}

impl Lsp {
    /// Sem servidores: o estado dos testes e do terminal até `enable`.
    pub fn disabled() -> Self {
        Self {
            launcher: None,
            waker: Waker::default(),
            authorizer: Authorizer::new(Permission::Deny),
            servers: HashMap::new(),
            asked: HashMap::new(),
            declined: HashSet::new(),
            diagnostics: HashMap::new(),
            find_program: servers::find_program,
        }
    }

    /// Liga o cliente com a permissão de `security.external-processes`.
    pub fn enable(&mut self, launcher: Box<dyn Launcher>, processes: Permission) {
        self.launcher = Some(launcher);
        self.authorizer = Authorizer::new(processes);
    }

    /// Troca a busca de programas no `PATH` (testes).
    pub fn set_program_finder(&mut self, find: fn(&str) -> Option<PathBuf>) {
        self.find_program = find;
    }

    pub fn waker(&self) -> Waker {
        self.waker.clone()
    }

    /// Diagnósticos de um arquivo.
    pub fn diagnostics(&self, path: &Path) -> Option<&Published> {
        self.diagnostics.get(path)
    }

    /// Nomes dos servidores em execução, em ordem.
    pub fn running(&self) -> Vec<&'static str> {
        let mut names: Vec<_> = self.servers.keys().copied().collect();
        names.sort_unstable();
        names
    }

    /// Processa o que os servidores mandaram e sincroniza os documentos.
    pub fn sync(&mut self, context: Context<'_>) -> Sync {
        let mut sync = Sync::default();
        if self.launcher.is_none() {
            return sync;
        }
        self.receive(&mut sync);
        for server in self.servers.values_mut() {
            server.sync_documents(&context.documents);
        }
        if let Some(root) = context.root
            && context.may_start
            && context.may_ask
            && self.asked.is_empty()
        {
            self.maybe_ask(root, &context.documents, &mut sync);
        }
        sync
    }

    fn receive(&mut self, sync: &mut Sync) {
        let mut closed = Vec::new();
        for (name, server) in &mut self.servers {
            while let Some(event) = server.connection.try_next() {
                match event {
                    Event::Message(message) => match server.handle(message) {
                        Handled::Nothing => {}
                        Handled::Answer(answer) => sync.answers.push(answer),
                        Handled::Refused => {
                            closed.push((*name, "recusou a inicialização"));
                            break;
                        }
                        Handled::Diagnostics(path, items) => {
                            sync.changed = true;
                            if items.is_empty() {
                                self.diagnostics.remove(&path);
                            } else {
                                let encoding = server.encoding();
                                self.diagnostics.insert(
                                    path,
                                    Published {
                                        server: name,
                                        encoding,
                                        items,
                                    },
                                );
                            }
                        }
                    },
                    Event::Closed => closed.push((*name, "encerrou")),
                }
            }
        }
        for (name, what) in closed {
            sync.changed = true;
            sync.notices.push(format!(
                "O servidor de linguagem {name} {what}; os diagnósticos dele foram apagados."
            ));
            self.diagnostics
                .retain(|_, published| published.server != name);
            if let Some(server) = self.servers.remove(name) {
                // O processo é encerrado sem segurar a interface.
                drop(server.stop());
            }
            // Não pede de novo nesta sessão: um servidor que cai na partida
            // cairia de novo a cada arquivo aberto.
            self.declined.insert(name);
        }
    }

    fn maybe_ask(&mut self, root: &Path, documents: &[OpenDocument<'_>], sync: &mut Sync) {
        // Só arquivos do projeto pedem servidor: os de fora não seriam enviados.
        for document in documents
            .iter()
            .filter(|document| document.path.starts_with(root))
        {
            let Some((spec, language)) = servers::for_path(document.path) else {
                continue;
            };
            if self.servers.contains_key(spec.name) || self.declined.contains(spec.name) {
                continue;
            }
            let Some(program) = (self.find_program)(spec.program) else {
                self.declined.insert(spec.name);
                sync.notices.push(format!(
                    "{} não está instalado: sem diagnósticos para {language}.",
                    spec.program
                ));
                continue;
            };
            let operation = ExternalOperation {
                kind: OperationKind::Process,
                target: program.display().to_string(),
                purpose: format!("diagnósticos de {language} em {}", root.display()),
            };
            match self.authorizer.request(operation) {
                Authorization::Denied => {
                    self.declined.insert(spec.name);
                    sync.notices.push(format!(
                        "{} não foi iniciado: security.external-processes está em \"deny\".",
                        spec.name
                    ));
                }
                Authorization::Pending(id) => {
                    self.asked.insert(id, (spec, root.to_path_buf()));
                    sync.ask = Some(StartRequest {
                        id,
                        server: spec.name,
                        program,
                    });
                    return;
                }
            }
        }
    }

    /// O usuário autorizou iniciar o servidor. Devolve um aviso de falha.
    pub fn grant(&mut self, id: AuthorizationId) -> Option<String> {
        let (spec, root) = self.asked.remove(&id)?;
        let grant = self.authorizer.grant(id).ok()?;
        let program = PathBuf::from(grant.consume().target);
        let launcher = self.launcher.as_ref()?;
        match launcher.launch(spec, &program, &root) {
            Ok(launched) => {
                let server = Server::start(spec, launched, root, self.waker.clone());
                self.servers.insert(spec.name, server);
                None
            }
            Err(error) => {
                self.declined.insert(spec.name);
                tracing::warn!(event = "lsp.start-failed", server = spec.name, kind = ?error.kind(), "falha ao iniciar o servidor de linguagem");
                Some(format!("Não foi possível iniciar {}.", spec.name))
            }
        }
    }

    /// Pede ao servidor do documento a documentação ou a definição do que
    /// está em `byte`. A resposta chega numa sincronização seguinte, em
    /// [`Sync::answers`]. `Err` explica por que não deu para pedir.
    pub fn query(
        &mut self,
        query: Query,
        document: &OpenDocument<'_>,
        byte: usize,
    ) -> Result<(), String> {
        let Some((spec, language)) = servers::for_path(document.path) else {
            return Err("Nenhum servidor de linguagem para este arquivo.".into());
        };
        let Some(server) = self.servers.get_mut(spec.name) else {
            return Err(format!("{} não está em execução.", spec.name));
        };
        let State::Ready(encoding) = server.state else {
            return Err(format!("{} ainda está iniciando.", spec.name));
        };
        if !document.path.starts_with(&server.root) {
            return Err("O arquivo está fora do projeto do servidor de linguagem.".into());
        }
        // O servidor precisa ver o texto em que a posição foi calculada.
        server.sync_document(document, language);
        let position = diagnostics::LspPosition::from_byte(document.buffer, byte, encoding);
        let id = server.connection.request(
            query.method(),
            json!({
                "textDocument": { "uri": uri::from_path(document.path) },
                "position": { "line": position.line, "character": position.character }
            }),
        );
        server.pending.insert(
            id,
            Pending {
                query,
                document: document.id,
                revision: document.revision,
                byte,
            },
        );
        Ok(())
    }

    /// O usuário recusou: não pergunta de novo nesta sessão.
    pub fn deny(&mut self, id: AuthorizationId) {
        if let Some((spec, _)) = self.asked.remove(&id) {
            self.declined.insert(spec.name);
        }
        let _ = self.authorizer.deny(id);
    }

    /// Encerra os servidores em paralelo, com `shutdown` e `exit`, e espera
    /// todos (no máximo [`SHUTDOWN_WAIT`] mais [`EXIT_GRACE`]).
    pub fn shutdown(&mut self) {
        let stopping: Vec<_> = self
            .servers
            .drain()
            .map(|(_, server)| server.stop())
            .collect();
        for handle in stopping {
            let _ = handle.join();
        }
        self.asked.clear();
        self.authorizer.cancel_all();
    }
}

impl Drop for Lsp {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Estado da conexão com um servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    /// Esperando a resposta de `initialize` (id do pedido).
    Initializing(u64),
    Ready(Encoding),
}

/// Resultado de uma mensagem do servidor.
enum Handled {
    Nothing,
    Answer(Answer),
    /// O servidor respondeu `initialize` com erro.
    Refused,
    Diagnostics(PathBuf, Vec<Diagnostic>),
}

/// Documento já aberto no servidor.
#[derive(Debug, Clone)]
struct Synced {
    path: PathBuf,
    version: i32,
    revision: u64,
    stamp: Option<FileStamp>,
}

struct Server {
    spec: &'static ServerSpec,
    /// Raiz autorizada: só documentos dentro dela vão para o servidor.
    root: PathBuf,
    connection: Connection,
    child: Option<Child>,
    state: State,
    documents: HashMap<DocumentId, Synced>,
    pending: HashMap<u64, Pending>,
}

impl Server {
    fn start(spec: &'static ServerSpec, launched: Launched, root: PathBuf, waker: Waker) -> Self {
        let mut connection = Connection::new(launched.reader, launched.writer, waker);
        let root_uri = uri::from_path(&root);
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let id = connection.request(
            "initialize",
            json!({
                "processId": std::process::id(),
                "clientInfo": { "name": "rte", "version": env!("CARGO_PKG_VERSION") },
                "rootUri": root_uri,
                "workspaceFolders": [{ "uri": root_uri, "name": name }],
                "capabilities": {
                    "general": { "positionEncodings": ["utf-8", "utf-16"] },
                    "textDocument": {
                        "synchronization": { "didSave": true, "dynamicRegistration": false },
                        "publishDiagnostics": { "relatedInformation": false, "versionSupport": false }
                    },
                    "window": { "workDoneProgress": false },
                    "workspace": { "workspaceFolders": true, "configuration": true }
                }
            }),
        );
        Self {
            spec,
            root,
            connection,
            child: launched.child,
            state: State::Initializing(id),
            documents: HashMap::new(),
            pending: HashMap::new(),
        }
    }

    fn encoding(&self) -> Encoding {
        match self.state {
            State::Ready(encoding) => encoding,
            _ => Encoding::default(),
        }
    }

    /// Trata uma mensagem do servidor.
    fn handle(&mut self, message: Incoming) -> Handled {
        match message {
            Incoming::Response { id, result } => {
                if let Some(pending) = self.pending.remove(&id) {
                    let encoding = self.encoding();
                    return Handled::Answer(match result {
                        Err(_) => Answer::Failed {
                            what: pending.query.what(),
                        },
                        Ok(value) => match pending.query {
                            Query::Hover => Answer::Hover {
                                document: pending.document,
                                revision: pending.revision,
                                byte: pending.byte,
                                text: hover_text(&value),
                            },
                            Query::Definition => Answer::Definition {
                                document: pending.document,
                                revision: pending.revision,
                                byte: pending.byte,
                                targets: targets(&value, encoding),
                            },
                        },
                    });
                }
                if self.state == State::Initializing(id) {
                    match result {
                        Ok(value) => {
                            let capabilities = value.get("capabilities").unwrap_or(&Value::Null);
                            self.state = State::Ready(Encoding::negotiated(capabilities));
                            self.connection.notify("initialized", json!({}));
                        }
                        Err(_) => {
                            tracing::warn!(
                                event = "lsp.initialize-failed",
                                server = self.spec.name,
                                "o servidor recusou a inicialização"
                            );
                            return Handled::Refused;
                        }
                    }
                }
                Handled::Nothing
            }
            Incoming::Notification { method, params } => {
                match (method == "textDocument/publishDiagnostics")
                    .then(|| diagnostics::parse_publish(&params))
                    .flatten()
                {
                    Some((path, items)) => Handled::Diagnostics(path, items),
                    None => Handled::Nothing,
                }
            }
            Incoming::Request { id, method, params } => {
                // O editor ainda não tem configuração por servidor: cada item
                // pedido recebe `null`, o padrão do servidor.
                let result = if method == "workspace/configuration" {
                    let count = params
                        .get("items")
                        .and_then(Value::as_array)
                        .map_or(0, Vec::len);
                    Value::Array(vec![Value::Null; count])
                } else {
                    Value::Null
                };
                self.connection.respond(id, result);
                Handled::Nothing
            }
        }
    }

    /// Abre, atualiza, salva e fecha documentos no servidor.
    fn sync_documents(&mut self, documents: &[OpenDocument<'_>]) {
        if !matches!(self.state, State::Ready(_)) {
            return;
        }
        let mine: Vec<_> = documents
            .iter()
            .filter_map(|document| {
                // Arquivos fora do projeto autorizado não vão para o servidor.
                servers::for_path(document.path)
                    .filter(|_| document.path.starts_with(&self.root))
                    .filter(|(spec, _)| spec.name == self.spec.name)
                    .map(|(_, language)| (document, language))
            })
            .collect();
        let gone: Vec<DocumentId> = self
            .documents
            .iter()
            .filter(|(id, synced)| {
                !mine
                    .iter()
                    .any(|(document, _)| document.id == **id && document.path == synced.path)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(synced) = self.documents.remove(&id) {
                self.connection.notify(
                    "textDocument/didClose",
                    json!({ "textDocument": { "uri": uri::from_path(&synced.path) } }),
                );
            }
        }
        for (document, language) in mine {
            self.sync_document(document, language);
        }
    }

    /// Abre ou atualiza um documento no servidor.
    fn sync_document(&mut self, document: &OpenDocument<'_>, language: &str) {
        // Documento salvo com outro nome: fecha o caminho antigo e abre o novo.
        if let Some(synced) = self.documents.get(&document.id)
            && synced.path != document.path
        {
            let old = uri::from_path(&synced.path);
            self.documents.remove(&document.id);
            self.connection.notify(
                "textDocument/didClose",
                json!({ "textDocument": { "uri": old } }),
            );
        }
        let uri = uri::from_path(document.path);
        match self.documents.get_mut(&document.id) {
            None => {
                self.connection.notify(
                    "textDocument/didOpen",
                    json!({ "textDocument": {
                        "uri": uri, "languageId": language, "version": 1,
                        "text": document.buffer.text()
                    } }),
                );
                self.documents.insert(
                    document.id,
                    Synced {
                        path: document.path.to_path_buf(),
                        version: 1,
                        revision: document.revision,
                        stamp: document.stamp,
                    },
                );
            }
            Some(synced) => {
                if synced.revision != document.revision {
                    synced.version += 1;
                    synced.revision = document.revision;
                    self.connection.notify(
                        "textDocument/didChange",
                        json!({
                            "textDocument": { "uri": uri, "version": synced.version },
                            "contentChanges": [{ "text": document.buffer.text() }]
                        }),
                    );
                }
                if synced.stamp != document.stamp {
                    synced.stamp = document.stamp;
                    self.connection.notify(
                        "textDocument/didSave",
                        json!({ "textDocument": { "uri": uri } }),
                    );
                }
            }
        }
    }
}

impl Server {
    /// Encerra numa thread própria: `shutdown`, espera a resposta, `exit`,
    /// fecha a entrada do servidor e, se ele não sair a tempo, mata o
    /// processo. Um servidor que ainda não respondeu `initialize` só tem a
    /// entrada fechada.
    fn stop(self) -> thread::JoinHandle<()> {
        let Self {
            mut connection,
            child,
            state,
            ..
        } = self;
        thread::spawn(move || {
            if matches!(state, State::Ready(_)) {
                let id = connection.request("shutdown", Value::Null);
                let deadline = Instant::now() + SHUTDOWN_WAIT;
                'wait: while Instant::now() < deadline && !connection.is_closed() {
                    while let Some(event) = connection.try_next() {
                        if matches!(event, Event::Message(Incoming::Response { id: answered, .. }) if answered == id)
                        {
                            break 'wait;
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
                connection.notify("exit", Value::Null);
            }
            drop(connection);
            let Some(mut child) = child else {
                return;
            };
            let deadline = Instant::now() + EXIT_GRACE;
            while Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                thread::sleep(Duration::from_millis(10));
            }
            let _ = child.kill();
            let _ = child.wait();
        })
    }
}

/// Texto do hover: `MarkupContent`, `MarkedString` ou uma lista deles. As
/// cercas de código do Markdown saem; o resto fica como veio.
fn hover_text(value: &Value) -> Option<String> {
    fn piece(value: &Value) -> Option<String> {
        match value {
            Value::String(text) => Some(text.clone()),
            Value::Object(object) => object.get("value")?.as_str().map(str::to_owned),
            _ => None,
        }
    }
    let contents = value.get("contents")?;
    let pieces: Vec<String> = match contents {
        Value::Array(items) => items.iter().filter_map(piece).collect(),
        other => piece(other).into_iter().collect(),
    };
    // Sem as cercas, e sem linhas em branco seguidas que elas deixam.
    let mut lines: Vec<&str> = Vec::new();
    let joined = pieces.join("\n\n");
    for line in joined.lines() {
        if line.trim_start().starts_with("```") {
            continue;
        }
        if line.trim().is_empty() && lines.last().is_none_or(|last| last.trim().is_empty()) {
            continue;
        }
        lines.push(line);
    }
    let text = lines.join("\n");
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// Destinos de `textDocument/definition`: `Location`, `LocationLink` ou uma
/// lista de um deles. URIs que não são arquivos locais ficam de fora.
fn targets(value: &Value, encoding: Encoding) -> Vec<Target> {
    fn one(value: &Value, encoding: Encoding) -> Option<Target> {
        let (uri, range) = match value.get("targetUri") {
            Some(uri) => (
                uri,
                value
                    .get("targetSelectionRange")
                    .or_else(|| value.get("targetRange"))?,
            ),
            None => (value.get("uri")?, value.get("range")?),
        };
        Some(Target {
            path: uri::to_path(uri.as_str()?)?,
            start: diagnostics::LspPosition::parse(range.get("start")?)?,
            end: diagnostics::LspPosition::parse(range.get("end")?)?,
            encoding,
        })
    }
    match value {
        Value::Array(items) => items
            .iter()
            .filter_map(|item| one(item, encoding))
            .collect(),
        Value::Null => Vec::new(),
        other => one(other, encoding).into_iter().collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_shape_of_hover() {
        let markup = json!({ "contents": { "kind": "markdown", "value": "```rust\nfn main()\n```\n\nPonto de entrada." } });
        assert_eq!(
            hover_text(&markup).as_deref(),
            Some("fn main()\n\nPonto de entrada.")
        );
        let list = json!({ "contents": ["texto", { "language": "rust", "value": "u32" }] });
        assert_eq!(hover_text(&list).as_deref(), Some("texto\n\nu32"));
        let fenced = json!({ "contents": { "kind": "markdown", "value": "```rust\nmod a\n```\n\n```rust\nfn b()\n```\n\n\nDoc." } });
        assert_eq!(
            hover_text(&fenced).as_deref(),
            Some("mod a\n\nfn b()\n\nDoc.")
        );
        assert_eq!(hover_text(&json!({ "contents": "" })), None);
        assert_eq!(hover_text(&Value::Null), None);
    }

    #[test]
    fn reads_locations_and_links() {
        let range =
            json!({ "start": { "line": 1, "character": 2 }, "end": { "line": 1, "character": 5 } });
        let location = json!({ "uri": "file:///p/a.rs", "range": range });
        let link = json!({
            "targetUri": "file:///p/b.rs",
            "targetRange": { "start": { "line": 0, "character": 0 }, "end": { "line": 9, "character": 0 } },
            "targetSelectionRange": range
        });
        let found = targets(
            &json!([location, link, { "uri": "https://x", "range": range }]),
            Encoding::Utf8,
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].path, PathBuf::from("/p/b.rs"));
        assert_eq!((found[1].start.character, found[1].end.character), (2, 5));
        assert_eq!(targets(&location, Encoding::Utf16).len(), 1);
        assert!(targets(&Value::Null, Encoding::Utf8).is_empty());
    }
}
