use crate::{
    cli::LaunchOptions,
    config::{LoggingPolicy, Preferences},
    error::InitializationError,
    workspace::Workspace,
};

/// Estado obtido antes de inicializar o frontend.
#[derive(Debug, PartialEq, Eq)]
pub struct Application {
    pub preferences: Preferences,
    pub workspace: Workspace,
    pub logging: LoggingPolicy,
}

impl Application {
    pub fn new(options: LaunchOptions, defaults: Preferences, logging: LoggingPolicy) -> Self {
        Self {
            preferences: defaults.resolve(&options),
            workspace: Workspace {
                target: options.path,
            },
            logging,
        }
    }

    pub fn start(self) -> Result<(), InitializationError> {
        self.preferences.presentation.initialize()
    }
}
