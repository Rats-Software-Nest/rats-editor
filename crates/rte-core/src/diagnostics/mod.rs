//! Diagnósticos e contrato com o `rats-logging` (H.02, H.07, H.09).
//!
//! O editor monta [`Diagnostic`]s com um código estável e campos tipados. O
//! [`Redactor`] aplica a política de dados sensíveis antes de qualquer saída, e
//! um [`LogSink`] recebe o registro pronto. Quando o `rats-logging` for
//! integrado, o sink emitirá eventos `tracing` com os mesmos nomes de campo e o
//! [`LogContract`] preencherá `Config` e `FilePolicy`.

use crate::{
    app::SessionId,
    config::{LogLevel, LoggingPolicy},
    error::ErrorCode,
    identity::IDENTITY,
    security::paths,
};
use std::{
    fmt,
    path::{Path, PathBuf},
    time::Duration,
};

/// Marcador de valor omitido, igual ao do `rats-logging`.
pub const REDACTED: &str = "[REDACTED]";
/// Tamanho máximo de um texto registrado, em caracteres, igual ao do
/// `rats-logging`.
pub const MAX_TEXT: usize = 1024;
/// Quantidade máxima de campos por registro, igual à do `rats-logging`.
pub const MAX_FIELDS: usize = 16;

/// Valor de um campo de diagnóstico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Field {
    Text(String),
    Integer(i64),
    /// Caminho de arquivo: omitido a menos que `logging.record-paths` esteja
    /// ligado.
    Path(PathBuf),
    /// Valor que nunca é registrado.
    Sensitive,
}

/// Evento de diagnóstico antes da política de dados sensíveis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub level: LogLevel,
    /// Código estável no formato `área.motivo`.
    pub event: &'static str,
    pub message: String,
    pub fields: Vec<(&'static str, Field)>,
}

impl Diagnostic {
    pub fn new(level: LogLevel, event: &'static str, message: impl Into<String>) -> Self {
        Self {
            level,
            event,
            message: message.into(),
            fields: Vec::new(),
        }
    }

    /// Diagnóstico de um erro do editor. A mensagem é o `Display` do erro, que
    /// nunca inclui caminhos nem valores do usuário.
    pub fn from_error<E: ErrorCode + fmt::Display + ?Sized>(level: LogLevel, error: &E) -> Self {
        Self::new(level, error.code(), error.to_string())
    }

    pub fn with(mut self, name: &'static str, field: Field) -> Self {
        self.fields.push((name, field));
        self
    }
}

/// Registro pronto para sair: textos escapados, limitados e sem dados
/// sensíveis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRecord {
    pub level: LogLevel,
    pub event: &'static str,
    pub message: String,
    pub fields: Vec<(&'static str, String)>,
}

/// Aplica a política de dados sensíveis (H.07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Redactor {
    record_paths: bool,
    home: Option<PathBuf>,
}

impl Redactor {
    /// `home` abrevia caminhos dentro dele como `~` quando caminhos podem ser
    /// registrados.
    pub fn new(record_paths: bool, home: Option<&Path>) -> Self {
        Self {
            record_paths,
            home: home
                .filter(|path| path.is_absolute())
                .map(Path::to_path_buf),
        }
    }

    pub fn render(&self, diagnostic: &Diagnostic) -> LogRecord {
        let mut fields: Vec<_> = diagnostic
            .fields
            .iter()
            .take(MAX_FIELDS)
            .map(|(name, field)| (*name, self.field(name, field)))
            .collect();
        if diagnostic.fields.len() > MAX_FIELDS {
            fields.push((
                "omitted_fields",
                (diagnostic.fields.len() - MAX_FIELDS).to_string(),
            ));
        }
        LogRecord {
            level: diagnostic.level,
            event: diagnostic.event,
            message: clean(&diagnostic.message),
            fields,
        }
    }

    /// Campos de [`PATH_FIELDS`] são omitidos mesmo como texto quando caminhos
    /// não podem ser registrados.
    fn hides(&self, name: &str) -> bool {
        !self.record_paths && PATH_FIELDS.contains(&name)
    }

    fn field(&self, name: &str, field: &Field) -> String {
        match field {
            Field::Text(_) | Field::Integer(_) if self.hides(name) => REDACTED.to_owned(),
            Field::Text(text) => clean(text),
            Field::Integer(value) => value.to_string(),
            Field::Sensitive => REDACTED.to_owned(),
            Field::Path(_) if !self.record_paths => REDACTED.to_owned(),
            Field::Path(path) => {
                let shown = match &self.home {
                    Some(home) => match path.strip_prefix(home) {
                        Ok(rest) if rest.as_os_str().is_empty() => PathBuf::from("~"),
                        Ok(rest) => Path::new("~").join(rest),
                        Err(_) => path.clone(),
                    },
                    None => path.clone(),
                };
                truncate(paths::display(&shown))
            }
        }
    }
}

/// Escapa a barra invertida e os caracteres de
/// [`paths::display`](crate::security::paths::display), e limita o tamanho.
fn clean(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\\' {
            escaped.push_str("\\\\");
        } else if paths::needs_escape(c) {
            escaped.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            escaped.push(c);
        }
    }
    truncate(escaped)
}

fn truncate(text: String) -> String {
    match text.char_indices().nth(MAX_TEXT) {
        Some((index, _)) => format!("{}…", &text[..index]),
        None => text,
    }
}

/// Destino dos registros.
pub trait LogSink {
    fn record(&mut self, record: LogRecord);
}

/// Sink em memória, para testes e para mostrar diagnósticos recentes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemorySink {
    pub records: Vec<LogRecord>,
}

impl LogSink for MemorySink {
    fn record(&mut self, record: LogRecord) {
        self.records.push(record);
    }
}

/// Filtra pelo nível da política, aplica o [`Redactor`] e entrega ao sink.
#[derive(Debug)]
pub struct DiagnosticLog<S> {
    level: LogLevel,
    redactor: Redactor,
    sink: S,
}

impl<S: LogSink> DiagnosticLog<S> {
    pub fn new(policy: &LoggingPolicy, home: Option<&Path>, sink: S) -> Self {
        Self {
            level: policy.level,
            redactor: Redactor::new(policy.record_paths, home),
            sink,
        }
    }

    /// Registra o diagnóstico se o nível permitir. Devolve se foi registrado.
    pub fn emit(&mut self, diagnostic: &Diagnostic) -> bool {
        if !includes(self.level, diagnostic.level) {
            return false;
        }
        self.sink.record(self.redactor.render(diagnostic));
        true
    }

    pub fn sink(&self) -> &S {
        &self.sink
    }
}

/// `threshold` deixa passar `level`: `info` inclui `warn` e `error`.
pub fn includes(threshold: LogLevel, level: LogLevel) -> bool {
    let rank = |l: LogLevel| {
        LogLevel::ALL
            .iter()
            .position(|&o| o == l)
            .expect("nível listado")
    };
    rank(level) <= rank(threshold)
}

/// Parâmetros que o editor entrega ao `rats-logging` (H.09).
///
/// Cada campo corresponde a um campo de `rats_logging::Config` ou
/// `FilePolicy`: `application`, `session_id`, nível padrão do filtro, arquivo
/// de destino, `max_bytes`, `retain_age`, `daily` e `redact_fields`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogContract {
    pub application: &'static str,
    pub session_id: String,
    pub level: LogLevel,
    pub file: PathBuf,
    pub max_bytes: u64,
    pub retain_age: Duration,
    pub daily: bool,
    /// Campos que o coletor deve omitir além dos marcados como sensíveis.
    pub redact_fields: Vec<&'static str>,
}

/// Nomes de campo que carregam caminhos nos eventos do editor.
pub const PATH_FIELDS: [&str; 3] = ["path", "target", "workspace"];

impl LogContract {
    pub fn new(policy: &LoggingPolicy, session: SessionId) -> Self {
        Self {
            application: IDENTITY.name,
            // Só ASCII: o `rats-logging` recusa identificadores com espaço ou acento.
            session_id: format!("{:016x}", session.get()),
            level: policy.level,
            file: policy
                .directory
                .join(format!("{}.log", IDENTITY.executable)),
            max_bytes: u64::from(policy.max_file_mib) * 1024 * 1024,
            retain_age: Duration::from_secs(u64::from(policy.retention_days) * 24 * 60 * 60),
            daily: true,
            redact_fields: if policy.record_paths {
                Vec::new()
            } else {
                PATH_FIELDS.to_vec()
            },
        }
    }
}
