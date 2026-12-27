//! Configurações do editor (Frente F).
//!
//! [`Settings`] reúne as preferências tipadas, com padrões, chaves estáveis e
//! validação. [`resolve`] combina camadas em memória (padrão, usuário,
//! workspace e lançamento). [`Preferences`] é a seleção de lançamento usada
//! pela inicialização e [`LoggingPolicy`], o destino de logs.

mod error;
mod layers;
mod logging;
mod registry;
mod settings;

pub use error::SettingError;
pub use layers::{Issue, Layer, Resolution, Source, resolve};
pub use logging::{Environment, LoggingPolicy};
pub use registry::{Scope, SettingSpec, Value, ValueKind, layout_key};
pub use settings::{
    Animations, AppearanceSettings, Autosave, Density, ExternalChangePolicy, FrontendSettings,
    Indentation, LineEnding, LineNumbers, LogLevel, LoggingSettings, ModeSettings, OFFICIAL_THEMES,
    Permission, ProfileSettings, SavingSettings, SecuritySettings, Settings, StartupSettings,
    TextSettings,
};

use crate::{cli::LaunchOptions, frontend::Presentation, keymap::Keymap, modes::Mode};

/// Seleção de lançamento: modo, frontend e perfil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preferences {
    pub mode: Mode,
    pub presentation: Presentation,
    pub keymap: Keymap,
}

impl Default for Preferences {
    fn default() -> Self {
        Settings::default().preferences()
    }
}

impl Preferences {
    /// Aplica as seleções explícitas do CLI, que vencem a configuração.
    pub fn resolve(self, cli: &LaunchOptions) -> Self {
        Self {
            mode: cli.mode.unwrap_or(self.mode),
            presentation: cli.presentation.unwrap_or(self.presentation),
            keymap: cli.keymap.unwrap_or(self.keymap),
        }
    }
}
