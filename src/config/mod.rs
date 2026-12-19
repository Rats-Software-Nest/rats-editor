use crate::{
    app::IDENTITY, cli::LaunchOptions, error::ConfigurationError, frontend::Presentation,
    keymap::Keymap, modes::Mode,
};
use std::{
    env,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub mode: Mode,
    pub presentation: Presentation,
    pub keymap: Keymap,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            mode: Mode::Minimal,
            presentation: Presentation::Tui,
            keymap: Keymap::Classic,
        }
    }
}

impl Preferences {
    pub fn resolve(self, cli: &LaunchOptions) -> Self {
        Self {
            mode: cli.mode.unwrap_or(self.mode),
            presentation: cli.presentation.unwrap_or(self.presentation),
            keymap: cli.keymap.unwrap_or(self.keymap),
        }
    }
}

/// Destino de estado que o editor fornece ao futuro coletor de logs.
#[derive(Debug, PartialEq, Eq)]
pub struct LoggingPolicy {
    pub directory: PathBuf,
}

impl LoggingPolicy {
    pub fn from_environment() -> Result<Self, ConfigurationError> {
        let state_home = env::var_os("XDG_STATE_HOME").map(PathBuf::from);
        let home = env::var_os("HOME").map(PathBuf::from);
        Self::resolve(state_home.as_deref(), home.as_deref())
    }

    /// Resolve o destino sem criar diretórios, abrir arquivos ou configurar um coletor.
    pub fn resolve(
        state_home: Option<&Path>,
        home: Option<&Path>,
    ) -> Result<Self, ConfigurationError> {
        let base = state_home
            .filter(|path| path.is_absolute())
            .map(Path::to_path_buf)
            .or_else(|| {
                home.filter(|path| path.is_absolute())
                    .map(|path| path.join(".local").join("state"))
            })
            .ok_or(ConfigurationError::StateDirectoryUnavailable)?;

        Ok(Self {
            directory: base.join("rats").join(IDENTITY.directory).join("logs"),
        })
    }
}
