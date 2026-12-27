//! Logs em arquivo pelo `rats-logging` (I.10).
//!
//! O contrato vem de [`LogContract`] (Frente H): arquivo, nível, rotação,
//! retenção e campos omitidos. Aqui ele vira a configuração da biblioteca, o
//! diretório é criado só para o usuário e o coletor é instalado como global.

use rats_logging::{
    Backpressure, Config, Delivery, Destination, FilePolicy, Format, LevelFilter, Logger,
    PanicOptions,
};
use rte_core::{config::LogLevel, diagnostics::LogContract};
use std::{
    fs, io,
    num::{NonZeroU64, NonZeroUsize},
    path::Path,
};

/// Registros que cabem na fila antes de novos serem descartados.
pub const QUEUE_CAPACITY: usize = 4096;

/// Variável de ambiente com diretivas de filtro para depuração
/// (`RTE_LOG=debug` ou `RTE_LOG=info,rte_text=trace`).
pub const FILTER_VARIABLE: &str = "RTE_LOG";

/// Falha ao preparar os logs. O editor continua sem logs em arquivo.
#[derive(Debug)]
pub enum LoggingError {
    Directory(io::Error),
    Library(rats_logging::Error),
}

impl std::fmt::Display for LoggingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Directory(_) => f.write_str("não foi possível preparar o diretório de logs"),
            Self::Library(error) => write!(f, "rats-logging: {error}"),
        }
    }
}

impl std::error::Error for LoggingError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Directory(error) => Some(error),
            Self::Library(error) => Some(error),
        }
    }
}

/// Converte o contrato do editor na configuração do `rats-logging`.
pub fn logger_config(contract: &LogContract) -> Config {
    let policy = FilePolicy {
        max_bytes: NonZeroU64::new(contract.max_bytes),
        daily: contract.daily,
        retain_age: Some(contract.retain_age),
        ..FilePolicy::default()
    };
    let mut config = Config::new(
        contract.application,
        level_filter(contract.level),
        vec![Destination::file(Format::Json, &contract.file, policy)],
    );
    config.session_id = Some(contract.session_id.clone());
    // A escrita acontece numa thread própria, para o disco nunca travar a
    // interface. Com a fila cheia, o registro novo é descartado e contado.
    config.delivery = Delivery::Queued {
        capacity: NonZeroUsize::new(QUEUE_CAPACITY).expect("capacidade positiva"),
        backpressure: Backpressure::DropNewest,
    };
    config.redact_fields = contract
        .redact_fields
        .iter()
        .map(|field| (*field).to_owned())
        .collect();
    config
}

pub fn level_filter(level: LogLevel) -> LevelFilter {
    match level {
        LogLevel::Error => LevelFilter::ERROR,
        LogLevel::Warn => LevelFilter::WARN,
        LogLevel::Info => LevelFilter::INFO,
        LogLevel::Debug => LevelFilter::DEBUG,
        LogLevel::Trace => LevelFilter::TRACE,
    }
}

/// Cria o diretório de logs, monta o coletor e o instala como global, com o
/// gancho de pânico. Devolva o [`Logger`] ao fim para chamar `shutdown`.
pub fn start(contract: &LogContract) -> Result<Logger, LoggingError> {
    if let Some(directory) = contract.file.parent() {
        create_private_dir(directory).map_err(LoggingError::Directory)?;
    }
    let mut config = logger_config(contract);
    // Uma diretiva inválida na variável não impede os logs: fica o nível da
    // configuração.
    let _ = config.apply_env_filter(FILTER_VARIABLE);
    let logger = Logger::new(config).map_err(LoggingError::Library)?;
    logger.install_global().map_err(LoggingError::Library)?;
    logger
        .install_panic_hook(PanicOptions::default())
        .map_err(LoggingError::Library)?;
    Ok(logger)
}

/// Cria o diretório (e os ancestrais que faltarem) acessível só ao usuário,
/// como o `rats-logging` exige.
pub fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rte_core::{app::SessionId, config::LoggingPolicy};

    #[test]
    fn writes_redacted_records_to_file() {
        let dir = tempfile::tempdir().unwrap();
        let policy = LoggingPolicy {
            directory: dir.path().join("logs"),
            level: LogLevel::Info,
            retention_days: 7,
            max_file_mib: 1,
            record_paths: false,
        };
        let contract = LogContract::new(&policy, SessionId::generate());
        create_private_dir(&policy.directory).unwrap();
        let logger = Logger::new(logger_config(&contract)).unwrap();
        logger.in_scope(|| {
            tracing::info!(path = "/home/alguem/segredo.txt", "documento aberto");
            tracing::debug!("abaixo do nível");
        });
        logger.shutdown().unwrap();

        let text = fs::read_to_string(&contract.file).unwrap();
        assert!(text.contains("documento aberto"));
        assert!(!text.contains("segredo"));
        assert!(!text.contains("abaixo do nível"));
        assert!(text.contains(&contract.session_id));
    }
}
