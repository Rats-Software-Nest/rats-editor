//! Onde o editor guarda configuração e estado.

use rte_core::app::IDENTITY;
use std::path::{Path, PathBuf};

/// Arquivos do usuário, resolvidos pelo `rats-config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Directories {
    /// Configuração comum a todos os apps rats (`~/.config/rats/config.toml`).
    pub global_config: Option<PathBuf>,
    /// Configuração do editor (`~/.config/rats/rats-editor/config.toml`).
    pub user_config: PathBuf,
    /// Diretório de estado (`~/.local/state/rats/rats-editor`).
    pub state: PathBuf,
}

impl Directories {
    /// Diretórios do sistema. `None` quando não há diretório pessoal.
    pub fn detect() -> Option<Self> {
        let dirs = rats_config::app_dirs(IDENTITY.directory)?;
        Some(Self {
            global_config: rats_config::config_dir().map(|dir| dir.join("config.toml")),
            user_config: dirs.config.join("config.toml"),
            state: dirs.state,
        })
    }

    /// Diretórios sob uma raiz escolhida, para testes e instalações portáteis.
    pub fn under(root: &Path) -> Self {
        Self {
            global_config: Some(root.join("config/rats/config.toml")),
            user_config: root
                .join("config/rats")
                .join(IDENTITY.directory)
                .join("config.toml"),
            state: root.join("state/rats").join(IDENTITY.directory),
        }
    }

    pub fn session_file(&self) -> PathBuf {
        self.state.join("session.toml")
    }

    pub fn recent_file(&self) -> PathBuf {
        self.state.join("recent.toml")
    }
}
