use super::settings::{LogLevel, LoggingSettings};
use crate::{error::ConfigurationError, identity::IDENTITY};
use std::{
    env,
    path::{Path, PathBuf},
};

/// Política de logs que o editor entrega ao futuro coletor (`rats-logging`).
///
/// O editor decide destino, nível, retenção e se caminhos podem aparecer nos
/// registros; abrir arquivos, rotacionar e escrever fica com a biblioteca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggingPolicy {
    pub directory: PathBuf,
    pub level: LogLevel,
    pub retention_days: u16,
    pub max_file_mib: u16,
    /// `false` pede que caminhos de arquivos sejam omitidos dos registros.
    pub record_paths: bool,
}

impl LoggingPolicy {
    pub fn from_environment() -> Result<Self, ConfigurationError> {
        Self::from_environment_with(&LoggingSettings::default())
    }

    /// Aplica `settings` sobre `XDG_STATE_HOME` e `HOME` do processo.
    pub fn from_environment_with(settings: &LoggingSettings) -> Result<Self, ConfigurationError> {
        let state_home = env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        let home = env::var_os("HOME").map(PathBuf::from);
        Self::configure(
            settings,
            Environment {
                state_home: state_home.as_deref(),
                home: home.as_deref(),
            },
        )
    }

    /// Resolve o destino padrão sem criar diretórios, abrir arquivos ou
    /// configurar um coletor.
    pub fn resolve(
        state_home: Option<&Path>,
        home: Option<&Path>,
    ) -> Result<Self, ConfigurationError> {
        Self::configure(
            &LoggingSettings::default(),
            Environment { state_home, home },
        )
    }

    /// Aplica as configurações de logging (F.10). Um diretório configurado
    /// substitui o destino XDG e precisa ser absoluto.
    pub fn configure(
        settings: &LoggingSettings,
        environment: Environment<'_>,
    ) -> Result<Self, ConfigurationError> {
        let directory = match &settings.directory {
            Some(path) if path.is_absolute() => path.clone(),
            Some(_) => return Err(ConfigurationError::LogDirectoryNotAbsolute),
            None => default_directory(environment)?,
        };
        Ok(Self {
            directory,
            level: settings.level,
            retention_days: settings.retention_days,
            max_file_mib: settings.max_file_mib,
            record_paths: settings.record_paths,
        })
    }
}

/// Variáveis de ambiente que influenciam o destino dos logs.
#[derive(Debug, Clone, Copy, Default)]
pub struct Environment<'a> {
    pub state_home: Option<&'a Path>,
    pub home: Option<&'a Path>,
}

fn default_directory(environment: Environment<'_>) -> Result<PathBuf, ConfigurationError> {
    let base = environment
        .state_home
        .filter(|path| path.is_absolute())
        .map(Path::to_path_buf)
        .or_else(|| {
            environment
                .home
                .filter(|path| path.is_absolute())
                .map(|path| path.join(".local").join("state"))
        })
        .ok_or(ConfigurationError::StateDirectoryUnavailable)?;
    Ok(base.join("rats").join(IDENTITY.directory).join("logs"))
}
