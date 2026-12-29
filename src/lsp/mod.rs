//! Cliente de servidores de linguagem (Frente N, parte 1: diagnósticos).
//!
//! O editor inicia um servidor por linguagem (rust-analyzer, pyright…) quando
//! um arquivo dela é aberto num projeto, no modo que tem a ferramenta de
//! diagnósticos, e só depois de o usuário autorizar aquela execução
//! (`security.external-processes`). Os documentos abertos são sincronizados
//! com o servidor (texto inteiro a cada revisão) e os diagnósticos que ele
//! publica ficam guardados por caminho.

pub mod client;
pub mod config;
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
use servers::{ServerSpec, ServerTable};
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Arc,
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
            .args(&spec.args)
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
    pub server: String,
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
    /// Sugestões para completar; `incomplete` pede um novo pedido a cada
    /// letra digitada.
    Completion {
        /// Número devolvido por [`Lsp::query`].
        ticket: u64,
        document: DocumentId,
        revision: u64,
        byte: usize,
        items: Vec<Completion>,
        incomplete: bool,
    },
    /// Trocas de um renomear, por arquivo. `Err` diz por que o editor não
    /// aplica a resposta (como criar ou renomear arquivos).
    Rename {
        ticket: u64,
        document: DocumentId,
        revision: u64,
        changes: Result<Vec<FileEdit>, String>,
    },
    /// Símbolos do documento ou do projeto.
    Symbols {
        ticket: u64,
        document: DocumentId,
        symbols: Vec<Symbol>,
    },
    /// O servidor recusou o pedido.
    Failed {
        ticket: u64,
        query: Query,
        what: &'static str,
    },
}

/// Lugar no código apontado pelo servidor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub start: diagnostics::LspPosition,
    pub end: diagnostics::LspPosition,
    pub encoding: Encoding,
}

/// Trecho do documento numa resposta, nas unidades negociadas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LspRange {
    pub start: diagnostics::LspPosition,
    pub end: diagnostics::LspPosition,
}

/// Uma sugestão para completar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completion {
    pub label: String,
    /// Detalhe curto, como a assinatura.
    pub detail: Option<String>,
    /// Abreviação do tipo (`fn`, `var`, `tipo`…).
    pub kind: Option<&'static str>,
    /// Texto usado para filtrar enquanto se digita.
    pub filter: String,
    /// Texto usado para ordenar.
    pub sort: String,
    /// Texto que entra no documento.
    pub text: String,
    /// Trecho que o texto substitui; sem ele, a palavra antes do cursor.
    pub range: Option<LspRange>,
    /// Outras trocas, como um `use` acrescentado no topo.
    pub additional: Vec<(LspRange, String)>,
    pub encoding: Encoding,
}

/// Trocas num arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEdit {
    pub path: PathBuf,
    pub edits: Vec<(LspRange, String)>,
    pub encoding: Encoding,
}

/// Símbolo de um documento ou do projeto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    /// Abreviação do tipo (`fn`, `tipo`…).
    pub kind: Option<&'static str>,
    /// Onde ele está: o módulo, o tipo ou a função que o contém.
    pub container: Option<String>,
    pub target: Target,
}

/// Tipo de pedido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Query {
    Hover,
    Definition,
    Completion,
    /// Renomear o símbolo (com o novo nome em [`Lsp::query_text`]).
    Rename,
    /// Símbolos do documento.
    DocumentSymbols,
    /// Símbolos do projeto (com a consulta em [`Lsp::query_text`]).
    WorkspaceSymbols,
}

impl Query {
    fn method(self) -> &'static str {
        match self {
            Self::Hover => "textDocument/hover",
            Self::Definition => "textDocument/definition",
            Self::Completion => "textDocument/completion",
            Self::Rename => "textDocument/rename",
            Self::DocumentSymbols => "textDocument/documentSymbol",
            Self::WorkspaceSymbols => "workspace/symbol",
        }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Hover => "a documentação",
            Self::Definition => "a definição",
            Self::Completion => "sugestões",
            Self::Rename => "como renomear",
            Self::DocumentSymbols | Self::WorkspaceSymbols => "os símbolos",
        }
    }
}

/// Pedido aguardando resposta.
#[derive(Debug, Clone)]
struct Pending {
    ticket: u64,
    query: Query,
    /// Caminho do documento, para símbolos que só trazem a posição.
    path: Option<PathBuf>,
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
    /// Servidores conhecidos, embutidos e configurados.
    table: ServerTable,
    servers: HashMap<String, Server>,
    asked: HashMap<AuthorizationId, (Arc<ServerSpec>, PathBuf)>,
    /// Servidores que não serão pedidos de novo nesta sessão.
    declined: HashSet<String>,
    diagnostics: HashMap<PathBuf, Published>,
    find_program: fn(&str) -> Option<PathBuf>,
    /// Último número dado a um pedido.
    tickets: u64,
}

/// Diagnósticos de um arquivo e quem os mandou.
#[derive(Debug, Clone)]
pub struct Published {
    pub server: String,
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
            table: ServerTable::builtin(),
            servers: HashMap::new(),
            asked: HashMap::new(),
            declined: HashSet::new(),
            diagnostics: HashMap::new(),
            find_program: servers::find_program,
            tickets: 0,
        }
    }

    /// Liga o cliente com a permissão de `security.external-processes`.
    pub fn enable(&mut self, launcher: Box<dyn Launcher>, processes: Permission) {
        self.launcher = Some(launcher);
        self.authorizer = Authorizer::new(processes);
    }

    /// Troca a tabela de servidores (configuração `[lsp]`). Vale para os
    /// servidores iniciados depois; os que já rodam continuam como estão.
    pub fn set_servers(&mut self, table: ServerTable) {
        self.table = table;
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
    pub fn running(&self) -> Vec<String> {
        let mut names: Vec<_> = self.servers.keys().cloned().collect();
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
            server.sync_documents(&self.table, &context.documents);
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
                            closed.push((name.clone(), "recusou a inicialização"));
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
                                        server: name.clone(),
                                        encoding,
                                        items,
                                    },
                                );
                            }
                        }
                    },
                    Event::Closed => closed.push((name.clone(), "encerrou")),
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
            if let Some(server) = self.servers.remove(&name) {
                // Pedidos sem resposta falham, para a interface não esperar
                // para sempre.
                let mut pending: Vec<_> = server.pending.values().cloned().collect();
                pending.sort_by_key(|pending| pending.ticket);
                sync.answers
                    .extend(pending.into_iter().map(|pending| Answer::Failed {
                        ticket: pending.ticket,
                        query: pending.query,
                        what: pending.query.what(),
                    }));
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
            let Some((spec, language)) = self.table.for_path(document.path) else {
                continue;
            };
            if self.servers.contains_key(&spec.name) || self.declined.contains(&spec.name) {
                continue;
            }
            let Some(program) = (self.find_program)(&spec.program) else {
                self.declined.insert(spec.name.clone());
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
                    self.declined.insert(spec.name.clone());
                    sync.notices.push(format!(
                        "{} não foi iniciado: security.external-processes está em \"deny\".",
                        spec.name
                    ));
                }
                Authorization::Pending(id) => {
                    sync.ask = Some(StartRequest {
                        id,
                        server: spec.name.clone(),
                        program,
                    });
                    self.asked.insert(id, (spec, root.to_path_buf()));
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
        match launcher.launch(&spec, &program, &root) {
            Ok(launched) => {
                let name = spec.name.clone();
                let server = Server::start(spec, launched, root, self.waker.clone());
                self.servers.insert(name, server);
                None
            }
            Err(error) => {
                self.declined.insert(spec.name.clone());
                tracing::warn!(event = "lsp.start-failed", server = spec.name.as_str(), kind = ?error.kind(), "falha ao iniciar o servidor de linguagem");
                Some(format!("Não foi possível iniciar {}.", spec.name))
            }
        }
    }

    /// Pede ao servidor do documento a documentação ou a definição do que
    /// está em `byte`. A resposta chega numa sincronização seguinte, em
    /// [`Sync::answers`], com o número devolvido aqui. `Err` explica por que
    /// não deu para pedir.
    pub fn query(
        &mut self,
        query: Query,
        document: &OpenDocument<'_>,
        byte: usize,
    ) -> Result<u64, String> {
        self.send(query, document, byte, "")
    }

    /// Como [`Self::query`], com um texto: o novo nome em
    /// [`Query::Rename`] e a consulta em [`Query::WorkspaceSymbols`].
    pub fn query_text(
        &mut self,
        query: Query,
        document: &OpenDocument<'_>,
        byte: usize,
        text: &str,
    ) -> Result<u64, String> {
        self.send(query, document, byte, text)
    }

    fn send(
        &mut self,
        query: Query,
        document: &OpenDocument<'_>,
        byte: usize,
        text: &str,
    ) -> Result<u64, String> {
        let Some((spec, language)) = self.table.for_path(document.path) else {
            return Err("Nenhum servidor de linguagem para este arquivo.".into());
        };
        self.tickets += 1;
        let ticket = self.tickets;
        let Some(server) = self.servers.get_mut(&spec.name) else {
            return Err(format!("{} não está em execução.", spec.name));
        };
        let State::Ready(encoding) = server.state else {
            return Err(format!("{} ainda está iniciando.", spec.name));
        };
        if !document.path.starts_with(&server.root) {
            return Err("O arquivo está fora do projeto do servidor de linguagem.".into());
        }
        // O servidor precisa ver o texto em que a posição foi calculada.
        server.sync_document(document, &language);
        let position = diagnostics::LspPosition::from_byte(document.buffer, byte, encoding);
        let text_document = json!({ "uri": uri::from_path(document.path) });
        let at = json!({ "line": position.line, "character": position.character });
        let params = match query {
            Query::Hover | Query::Definition | Query::Completion => {
                json!({ "textDocument": text_document, "position": at })
            }
            Query::Rename => {
                json!({ "textDocument": text_document, "position": at, "newName": text })
            }
            Query::DocumentSymbols => json!({ "textDocument": text_document }),
            Query::WorkspaceSymbols => json!({ "query": text }),
        };
        let id = server.connection.request(query.method(), params);
        server.pending.insert(
            id,
            Pending {
                ticket,
                query,
                path: Some(document.path.to_owned()),
                document: document.id,
                revision: document.revision,
                byte,
            },
        );
        Ok(ticket)
    }

    /// Caracteres que pedem sugestões neste arquivo, se o servidor está pronto.
    pub fn completion_triggers(&self, path: &Path) -> &[char] {
        self.table
            .for_path(path)
            .and_then(|(spec, _)| self.servers.get(&spec.name))
            .filter(|server| matches!(server.state, State::Ready(_)))
            .map_or(&[], |server| server.triggers.as_slice())
    }

    /// O usuário recusou: não pergunta de novo nesta sessão.
    pub fn deny(&mut self, id: AuthorizationId) {
        if let Some((spec, _)) = self.asked.remove(&id) {
            self.declined.insert(spec.name.clone());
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
    spec: Arc<ServerSpec>,
    /// Raiz autorizada: só documentos dentro dela vão para o servidor.
    root: PathBuf,
    connection: Connection,
    child: Option<Child>,
    state: State,
    documents: HashMap<DocumentId, Synced>,
    pending: HashMap<u64, Pending>,
    /// Caracteres que pedem sugestões ao serem digitados (como `.`).
    triggers: Vec<char>,
}

impl Server {
    fn start(spec: Arc<ServerSpec>, launched: Launched, root: PathBuf, waker: Waker) -> Self {
        let mut connection = Connection::new(launched.reader, launched.writer, waker);
        let root_uri = uri::from_path(&root);
        let name = root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| root.display().to_string());
        let mut params = json!({
            "processId": std::process::id(),
            "clientInfo": { "name": "rte", "version": env!("CARGO_PKG_VERSION") },
            "rootUri": root_uri,
            "workspaceFolders": [{ "uri": root_uri, "name": name }],
            "capabilities": {
                "general": { "positionEncodings": ["utf-8", "utf-16"] },
                "textDocument": {
                    "synchronization": { "didSave": true, "dynamicRegistration": false },
                    "publishDiagnostics": { "relatedInformation": false, "versionSupport": false },
                    "hover": { "contentFormat": ["markdown", "plaintext"] },
                    "definition": { "linkSupport": true },
                    "rename": { "prepareSupport": false },
                    "documentSymbol": { "hierarchicalDocumentSymbolSupport": true },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "insertReplaceSupport": false,
                            "documentationFormat": ["plaintext"]
                        },
                        "contextSupport": false
                    }
                },
                "window": { "workDoneProgress": false },
                "workspace": {
                    "workspaceFolders": true,
                    "configuration": true,
                    "symbol": { "dynamicRegistration": false },
                    "workspaceEdit": { "documentChanges": true, "resourceOperations": [] }
                }
            }
        });
        if !spec.initialization_options.is_null() {
            params["initializationOptions"] = spec.initialization_options.clone();
        }
        let id = connection.request("initialize", params);
        Self {
            spec,
            root,
            connection,
            child: launched.child,
            state: State::Initializing(id),
            documents: HashMap::new(),
            pending: HashMap::new(),
            triggers: Vec::new(),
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
                            ticket: pending.ticket,
                            query: pending.query,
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
                            Query::Rename => Answer::Rename {
                                ticket: pending.ticket,
                                document: pending.document,
                                revision: pending.revision,
                                changes: workspace_edit(&value, encoding),
                            },
                            Query::DocumentSymbols | Query::WorkspaceSymbols => Answer::Symbols {
                                ticket: pending.ticket,
                                document: pending.document,
                                symbols: symbols(&value, pending.path.as_deref(), encoding),
                            },
                            Query::Completion => {
                                let (items, incomplete) = completions(&value, encoding);
                                Answer::Completion {
                                    ticket: pending.ticket,
                                    document: pending.document,
                                    revision: pending.revision,
                                    byte: pending.byte,
                                    items,
                                    incomplete,
                                }
                            }
                        },
                    });
                }
                if self.state == State::Initializing(id) {
                    match result {
                        Ok(value) => {
                            let capabilities = value.get("capabilities").unwrap_or(&Value::Null);
                            self.state = State::Ready(Encoding::negotiated(capabilities));
                            self.triggers = trigger_characters(capabilities);
                            self.connection.notify("initialized", json!({}));
                            // Servidores que não pedem `workspace/configuration`
                            // (como o pyright em versões antigas) leem daqui.
                            if !self.spec.settings.is_null() {
                                self.connection.notify(
                                    "workspace/didChangeConfiguration",
                                    json!({ "settings": self.spec.settings }),
                                );
                            }
                        }
                        Err(_) => {
                            tracing::warn!(
                                event = "lsp.initialize-failed",
                                server = self.spec.name.as_str(),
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
                // Cada item pedido recebe a seção de `settings` da
                // configuração `[lsp]`, ou `null` (o padrão do servidor).
                let result = if method == "workspace/configuration" {
                    let items = params
                        .get("items")
                        .and_then(Value::as_array)
                        .map_or(&[][..], Vec::as_slice);
                    Value::Array(
                        items
                            .iter()
                            .map(|item| {
                                self.spec
                                    .section(item.get("section").and_then(Value::as_str))
                            })
                            .collect(),
                    )
                } else {
                    Value::Null
                };
                self.connection.respond(id, result);
                Handled::Nothing
            }
        }
    }

    /// Abre, atualiza, salva e fecha documentos no servidor.
    fn sync_documents(&mut self, table: &ServerTable, documents: &[OpenDocument<'_>]) {
        if !matches!(self.state, State::Ready(_)) {
            return;
        }
        let mine: Vec<_> = documents
            .iter()
            .filter_map(|document| {
                // Arquivos fora do projeto autorizado não vão para o servidor.
                table
                    .for_path(document.path)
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
            self.sync_document(document, &language);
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

/// Trocas de um `WorkspaceEdit`, em `changes` ou `documentChanges`.
fn workspace_edit(value: &Value, encoding: Encoding) -> Result<Vec<FileEdit>, String> {
    fn text_edits(value: &Value) -> Option<Vec<(LspRange, String)>> {
        value
            .as_array()?
            .iter()
            .map(|edit| {
                let range = edit.get("range")?;
                Some((
                    LspRange {
                        start: diagnostics::LspPosition::parse(range.get("start")?)?,
                        end: diagnostics::LspPosition::parse(range.get("end")?)?,
                    },
                    edit.get("newText")?.as_str()?.to_owned(),
                ))
            })
            .collect()
    }
    let invalid = || "A resposta do servidor não é um renomear válido.".to_owned();
    if value.is_null() {
        return Ok(Vec::new());
    }
    // Cada `TextDocumentEdit` fica separado, na ordem: as faixas de um valem
    // para o texto deixado pelos anteriores do mesmo arquivo.
    let mut files: Vec<FileEdit> = Vec::new();
    let mut push = |path: PathBuf, edits: Vec<(LspRange, String)>| {
        files.push(FileEdit {
            path,
            edits,
            encoding,
        });
    };
    if let Some(changes) = value.get("documentChanges").and_then(Value::as_array) {
        for change in changes {
            if change.get("kind").is_some() {
                return Err("O servidor quer criar, renomear ou apagar arquivos, o que o editor ainda não faz.".into());
            }
            let uri = change
                .pointer("/textDocument/uri")
                .and_then(Value::as_str)
                .ok_or_else(invalid)?;
            let path = uri::to_path(uri).ok_or_else(invalid)?;
            push(
                path,
                text_edits(change.get("edits").ok_or_else(invalid)?).ok_or_else(invalid)?,
            );
        }
    } else if let Some(changes) = value.get("changes").and_then(Value::as_object) {
        for (uri, edits) in changes {
            let path = uri::to_path(uri).ok_or_else(invalid)?;
            push(path, text_edits(edits).ok_or_else(invalid)?);
        }
    }
    Ok(files)
}

/// Quantos símbolos a paleta recebe de uma vez.
const SYMBOLS: usize = 2000;

/// `DocumentSymbol` (em árvore) ou `SymbolInformation`/`WorkspaceSymbol`.
fn symbols(value: &Value, document: Option<&Path>, encoding: Encoding) -> Vec<Symbol> {
    fn position(value: Option<&Value>) -> Option<diagnostics::LspPosition> {
        diagnostics::LspPosition::parse(value?)
    }
    fn walk(
        item: &Value,
        container: Option<&str>,
        document: Option<&Path>,
        encoding: Encoding,
        out: &mut Vec<Symbol>,
    ) {
        if out.len() >= SYMBOLS {
            return;
        }
        let Some(name) = item.get("name").and_then(Value::as_str) else {
            return;
        };
        let kind = item
            .get("kind")
            .and_then(Value::as_u64)
            .and_then(symbol_kind);
        let found = if let Some(location) = item.get("location") {
            // SymbolInformation ou WorkspaceSymbol (este pode vir sem `range`).
            let path = location
                .get("uri")
                .and_then(Value::as_str)
                .and_then(uri::to_path);
            path.map(|path| {
                let range = location.get("range");
                let start = position(range.and_then(|r| r.get("start"))).unwrap_or_default();
                let end = position(range.and_then(|r| r.get("end"))).unwrap_or(start);
                Target {
                    path,
                    start,
                    end,
                    encoding,
                }
            })
        } else {
            // DocumentSymbol: no documento pedido, na `selectionRange`.
            let range = item.get("selectionRange").or_else(|| item.get("range"));
            match (document, range) {
                (Some(path), Some(range)) => position(range.get("start")).map(|start| Target {
                    path: path.to_owned(),
                    start,
                    end: position(range.get("end")).unwrap_or(start),
                    encoding,
                }),
                _ => None,
            }
        };
        if let Some(target) = found {
            let container = item
                .get("containerName")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .or(container);
            out.push(Symbol {
                name: name.to_owned(),
                kind,
                container: container.map(str::to_owned),
                target,
            });
        }
        if let Some(children) = item.get("children").and_then(Value::as_array) {
            for child in children {
                walk(child, Some(name), document, encoding, out);
            }
        }
    }
    let mut out = Vec::new();
    for item in value.as_array().into_iter().flatten() {
        walk(item, None, document, encoding, &mut out);
    }
    out
}

/// Abreviação do `SymbolKind`.
fn symbol_kind(kind: u64) -> Option<&'static str> {
    Some(match kind {
        1 => "arq",
        2..=4 => "mod",
        5 | 10 | 11 | 23 | 26 => "tipo",
        6 | 9 | 12 => "fn",
        7 | 8 => "campo",
        13 => "var",
        14 => "const",
        22 => "membro",
        _ => return None,
    })
}

/// Caracteres de gatilho de `completionProvider`, só os de um caractere.
fn trigger_characters(capabilities: &Value) -> Vec<char> {
    capabilities
        .pointer("/completionProvider/triggerCharacters")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter_map(|text| {
            let mut chars = text.chars();
            let first = chars.next()?;
            chars.next().is_none().then_some(first)
        })
        .collect()
}

/// Sugestões para completar: no máximo tantas.
const COMPLETIONS: usize = 1000;

/// Itens de `CompletionList` ou de uma lista simples.
fn completions(value: &Value, encoding: Encoding) -> (Vec<Completion>, bool) {
    let (items, incomplete) = match value {
        Value::Array(items) => (items.as_slice(), false),
        Value::Object(_) => (
            value
                .get("items")
                .and_then(Value::as_array)
                .map_or(&[][..], Vec::as_slice),
            value
                .get("isIncomplete")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        ),
        _ => (&[][..], false),
    };
    let items = items
        .iter()
        .take(COMPLETIONS)
        .filter_map(|item| completion(item, encoding))
        .collect();
    (items, incomplete)
}

fn completion(item: &Value, encoding: Encoding) -> Option<Completion> {
    fn parse_range(value: &Value) -> Option<LspRange> {
        Some(LspRange {
            start: diagnostics::LspPosition::parse(value.get("start")?)?,
            end: diagnostics::LspPosition::parse(value.get("end")?)?,
        })
    }
    let label = item.get("label")?.as_str()?.to_owned();
    let snippet = item.get("insertTextFormat").and_then(Value::as_u64) == Some(2);
    let edit = item.get("textEdit");
    let (text, range) = match edit {
        Some(edit) => {
            let target = edit.get("range").or_else(|| edit.get("insert"))?;
            (
                edit.get("newText")?.as_str()?.to_owned(),
                Some(parse_range(target)?),
            )
        }
        None => (
            item.get("insertText")
                .and_then(Value::as_str)
                .unwrap_or(&label)
                .to_owned(),
            None,
        ),
    };
    let text = if snippet { strip_snippet(&text) } else { text };
    let additional = item
        .get("additionalTextEdits")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|edit| {
            Some((
                parse_range(edit.get("range")?)?,
                edit.get("newText")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    let text_field = |name: &str| item.get(name).and_then(Value::as_str).map(str::to_owned);
    Some(Completion {
        detail: text_field("detail").filter(|detail| !detail.is_empty()),
        kind: item.get("kind").and_then(Value::as_u64).and_then(kind_name),
        filter: text_field("filterText").unwrap_or_else(|| label.clone()),
        sort: text_field("sortText").unwrap_or_else(|| label.clone()),
        label,
        text,
        range,
        additional,
        encoding,
    })
}

/// Tira de um snippet os marcadores (`$0`, `${1:x}` vira `x`, `${1|a,b|}`
/// vira `a`); o editor ainda não navega entre eles.
fn strip_snippet(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    snippet_part(&mut text.chars().peekable(), &mut out, false);
    out
}

/// Lê até o fim, ou até o `}` que fecha o marcador quando `nested`.
fn snippet_part(
    chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
    out: &mut String,
    nested: bool,
) {
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                if let Some(next) = chars.next() {
                    out.push(next);
                }
            }
            '}' if nested => return,
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                while chars.peek().is_some_and(char::is_ascii_digit) {
                    chars.next();
                }
            }
            '$' if chars.peek() == Some(&'{') => {
                chars.next();
                while chars
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
                {
                    chars.next();
                }
                match chars.next() {
                    Some(':') => snippet_part(chars, out, true),
                    Some('|') => {
                        // Primeira opção; o resto até `|}` some.
                        let mut first = true;
                        while let Some(c) = chars.next() {
                            match c {
                                '\\' => {
                                    if let Some(next) = chars.next()
                                        && first
                                    {
                                        out.push(next);
                                    }
                                }
                                ',' => first = false,
                                '|' => {
                                    if chars.peek() == Some(&'}') {
                                        chars.next();
                                    }
                                    break;
                                }
                                c if first => out.push(c),
                                _ => {}
                            }
                        }
                    }
                    // `${1}` ou fim inesperado.
                    _ => {}
                }
            }
            c => out.push(c),
        }
    }
}

/// Abreviação do `CompletionItemKind`.
fn kind_name(kind: u64) -> Option<&'static str> {
    Some(match kind {
        2..=4 => "fn",
        5 => "campo",
        6 => "var",
        7 | 8 | 22 | 25 => "tipo",
        9 => "mod",
        10 => "prop",
        13 => "enum",
        14 => "chave",
        15 => "trecho",
        17 => "arq",
        19 => "pasta",
        20 => "item",
        21 => "const",
        23 => "evento",
        24 => "op",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_completion_lists_and_text_edits() {
        let list = json!({
            "isIncomplete": true,
            "items": [
                {
                    "label": "len",
                    "kind": 2,
                    "detail": "fn(&self) -> usize",
                    "textEdit": {
                        "range": { "start": { "line": 1, "character": 4 }, "end": { "line": 1, "character": 6 } },
                        "newText": "len()"
                    },
                    "additionalTextEdits": [{
                        "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 0 } },
                        "newText": "use x;\n"
                    }],
                    "sortText": "0001"
                },
                { "label": "push", "insertText": "push($1)$0", "insertTextFormat": 2, "filterText": "push" },
                { "detail": "sem rótulo" }
            ]
        });
        let (items, incomplete) = completions(&list, Encoding::Utf16);
        assert!(incomplete);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].text, "len()");
        assert_eq!(items[0].kind, Some("fn"));
        assert_eq!(items[0].sort, "0001");
        assert_eq!(items[0].range.unwrap().start.character, 4);
        assert_eq!(items[0].additional.len(), 1);
        assert_eq!(items[1].text, "push()");
        assert_eq!(items[1].range, None);
        let (plain, incomplete) = completions(&json!([{ "label": "a" }]), Encoding::Utf8);
        assert!(!incomplete);
        assert_eq!(plain[0].text, "a");
        assert!(completions(&Value::Null, Encoding::Utf8).0.is_empty());
    }

    #[test]
    fn reads_workspace_edits() {
        let file = "file:///p/src/a.rs";
        let edit = |line: u32| json!({ "range": { "start": { "line": line, "character": 0 }, "end": { "line": line, "character": 3 } }, "newText": "novo" });
        let changes = json!({ "changes": { file: [edit(0), edit(2)] } });
        let files = workspace_edit(&changes, Encoding::Utf8).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, PathBuf::from("/p/src/a.rs"));
        assert_eq!(files[0].edits.len(), 2);
        let documents = json!({ "documentChanges": [
            { "textDocument": { "uri": file, "version": 3 }, "edits": [edit(1)] },
            { "textDocument": { "uri": "file:///p/src/b.rs", "version": null }, "edits": [edit(4)] }
        ] });
        assert_eq!(workspace_edit(&documents, Encoding::Utf8).unwrap().len(), 2);
        let twice = json!({ "documentChanges": [
            { "textDocument": { "uri": file, "version": 3 }, "edits": [edit(0)] },
            { "textDocument": { "uri": file, "version": 4 }, "edits": [edit(5)] }
        ] });
        let files = workspace_edit(&twice, Encoding::Utf8).unwrap();
        assert_eq!(files.len(), 2, "entradas do mesmo arquivo ficam separadas");
        let create = json!({ "documentChanges": [{ "kind": "rename", "oldUri": file, "newUri": "file:///p/x.rs" }] });
        assert!(workspace_edit(&create, Encoding::Utf8).is_err());
        assert!(
            workspace_edit(
                &json!({ "changes": { file: [{ "newText": "x" }] } }),
                Encoding::Utf8
            )
            .is_err()
        );
        assert_eq!(workspace_edit(&Value::Null, Encoding::Utf8), Ok(Vec::new()));
    }

    #[test]
    fn reads_tree_and_flat_symbols() {
        let range = |line: u32| json!({ "start": { "line": line, "character": 4 }, "end": { "line": line, "character": 8 } });
        let tree = json!([{
            "name": "Ponto", "kind": 23, "range": range(0), "selectionRange": range(0),
            "children": [{ "name": "x", "kind": 8, "range": range(1), "selectionRange": range(1) }]
        }]);
        let found = symbols(&tree, Some(Path::new("/p/a.rs")), Encoding::Utf8);
        assert_eq!(found.len(), 2);
        assert_eq!(found[1].name, "x");
        assert_eq!(found[1].container.as_deref(), Some("Ponto"));
        assert_eq!(found[1].target.start.line, 1);
        assert_eq!(found[0].kind, Some("tipo"));
        let flat = json!([
            { "name": "main", "kind": 12, "location": { "uri": "file:///p/b.rs", "range": range(3) }, "containerName": "" },
            { "name": "sem_faixa", "kind": 12, "location": { "uri": "file:///p/c.rs" } }
        ]);
        let found = symbols(&flat, None, Encoding::Utf16);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].container, None);
        assert_eq!(found[0].target.path, PathBuf::from("/p/b.rs"));
        assert_eq!(found[1].target.start.line, 0);
    }

    #[test]
    fn strips_snippet_markers() {
        assert_eq!(strip_snippet("foo($1, ${2:bar})$0"), "foo(, bar)");
        assert_eq!(strip_snippet("${1|a,b|} \\$x"), "a $x");
        assert_eq!(strip_snippet("${1:foo ${2:bar}}!"), "foo bar!");
        assert_eq!(strip_snippet("${1}x"), "x");
    }

    #[test]
    fn reads_single_character_triggers() {
        let capabilities =
            json!({ "completionProvider": { "triggerCharacters": [".", "::", ":", ""] } });
        assert_eq!(trigger_characters(&capabilities), vec!['.', ':']);
        assert!(trigger_characters(&json!({})).is_empty());
    }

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
