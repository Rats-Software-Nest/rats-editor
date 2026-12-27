//! Estado da aplicação: identificação, ciclo de vida, documentos, abas,
//! armazenamento e sessão.

mod document;
mod error;
mod ids;
mod io;
pub mod path;
mod session;
mod state;
pub mod store;
mod tabs;

pub use document::{DocumentState, ExternalChange, LoadFailure, LoadState};
pub use error::{InitializationError, StateError};
pub use ids::{DocumentId, SessionId};
pub use io::{ExternalResolution, LoadOutcome, SaveFailure, SaveOutcome};
pub use session::SessionSnapshot;
pub use state::{
    Confirmation, ConfirmationToken, Decision, DestructiveAction, EditorState, Lifecycle,
    RECENT_LIMIT, Request,
};
pub use tabs::{SortKey, Tab};

pub use crate::identity::{IDENTITY, Identity};

use crate::{
    cli::LaunchOptions,
    config::{LoggingPolicy, Preferences, Settings},
    frontend::Presentation,
    workspace::Workspace,
};

/// Estado obtido antes de inicializar o frontend.
#[derive(Debug, PartialEq, Eq)]
pub struct Application {
    /// Seleção de lançamento. `preferences.mode` é o modo inicial e não
    /// acompanha trocas posteriores: o modo corrente é `state.mode()`.
    pub preferences: Preferences,
    /// Configuração resolvida (F.1). O CLI vence `settings.startup` e
    /// `settings.profile.keymap`; o resultado está em `preferences`.
    pub settings: Settings,
    pub workspace: Workspace,
    pub logging: LoggingPolicy,
    /// Estado central; fonte do modo corrente após a inicialização.
    pub state: EditorState,
}

impl Application {
    pub fn new(options: LaunchOptions, defaults: Preferences, logging: LoggingPolicy) -> Self {
        Self::with_session(options, defaults, logging, SessionId::generate())
    }

    /// Variante de [`Application::new`] com sessão escolhida pelo chamador.
    ///
    /// `defaults` substitui apenas modo, frontend e perfil da configuração
    /// padrão. Para uma configuração completa, use [`Application::configured`].
    pub fn with_session(
        options: LaunchOptions,
        defaults: Preferences,
        logging: LoggingPolicy,
        session: SessionId,
    ) -> Self {
        let mut settings = Settings::default();
        settings.startup.mode = defaults.mode;
        settings.startup.frontend = defaults.presentation;
        settings.profile.keymap = defaults.keymap;
        Self::configured(options, settings, logging, session)
    }

    /// Monta a aplicação a partir de uma configuração já resolvida (F.2).
    ///
    /// Ainda não há snapshot salvo para restaurar: o estado começa no modo já
    /// resolvido em `preferences`, com as regiões de `settings.modes.layout`.
    /// Quando a persistência existir, a restauração deve chamar
    /// [`EditorState::restore`] com `options.mode` sem resolver, para que o modo
    /// salvo vença o padrão e perca apenas para o CLI.
    pub fn configured(
        options: LaunchOptions,
        settings: Settings,
        logging: LoggingPolicy,
        session: SessionId,
    ) -> Self {
        let preferences = settings.preferences().resolve(&options);
        let mut state = EditorState::new(session, preferences.mode);
        state.apply_layout(&settings.modes.layout);
        Self {
            state,
            preferences,
            settings,
            workspace: Workspace {
                target: options.path,
            },
            logging,
        }
    }

    /// Inicializa o frontend e só então passa o estado a `Running` (B.02).
    ///
    /// Se o frontend falhar, o estado é encerrado sem confirmação, pois nada
    /// pôde ser editado. O núcleo não tem frontends: esta variante sempre falha.
    /// O executável usa [`Application::start_with`] com o frontend real.
    pub fn start(&mut self) -> Result<(), InitializationError> {
        self.start_with(Presentation::initialize)
    }

    /// Como [`Application::start`], com a inicialização do frontend escolhido
    /// feita por `initialize`, que devolve o frontend em caso de falha.
    pub fn start_with(
        &mut self,
        initialize: impl FnOnce(Presentation) -> Result<(), Presentation>,
    ) -> Result<(), InitializationError> {
        if let Err(frontend) = initialize(self.preferences.presentation) {
            self.state
                .abort_startup()
                .map_err(InitializationError::State)?;
            return Err(InitializationError::FrontendUnavailable(frontend));
        }
        self.state.start().map_err(InitializationError::State)
    }
}
