//! Estado da aplicação: identificação, ciclo de vida, documentos, abas,
//! armazenamento e sessão.

mod document;
mod ids;
mod io;
pub mod path;
mod session;
mod state;
pub mod store;
mod tabs;

pub use document::{DocumentState, ExternalChange, LoadFailure, LoadState};
pub use ids::{DocumentId, SessionId};
pub use io::{ExternalResolution, LoadOutcome, SaveFailure, SaveOutcome};
pub use session::SessionSnapshot;
pub use state::{
    Confirmation, ConfirmationToken, Decision, DestructiveAction, EditorState, Lifecycle,
    RECENT_LIMIT, Request,
};
pub use tabs::{SortKey, Tab};

use crate::{
    cli::LaunchOptions,
    config::{LoggingPolicy, Preferences},
    error::InitializationError,
    workspace::Workspace,
};

/// Identificação da aplicação no ecossistema (B.01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// Nome do projeto e do pacote.
    pub name: &'static str,
    /// Nome do executável.
    pub executable: &'static str,
    /// Versão declarada no manifesto.
    pub version: &'static str,
    /// Segmento usado nos diretórios `rats/<aplicação>` de estado e configuração.
    pub directory: &'static str,
}

/// Identificação de `rte`.
pub const IDENTITY: Identity = Identity {
    name: env!("CARGO_PKG_NAME"),
    executable: "rte",
    version: env!("CARGO_PKG_VERSION"),
    directory: "rats-editor",
};

/// Estado obtido antes de inicializar o frontend.
#[derive(Debug, PartialEq, Eq)]
pub struct Application {
    /// Seleção de lançamento. `preferences.mode` é o modo inicial e não
    /// acompanha trocas posteriores: o modo corrente é `state.mode()`.
    pub preferences: Preferences,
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
    /// Ainda não há snapshot salvo para restaurar: o estado começa no modo já
    /// resolvido em `preferences`. Quando a persistência existir, a restauração
    /// deve chamar [`EditorState::restore`] com `options.mode` sem resolver, para
    /// que o modo salvo vença o padrão e perca apenas para o CLI.
    pub fn with_session(
        options: LaunchOptions,
        defaults: Preferences,
        logging: LoggingPolicy,
        session: SessionId,
    ) -> Self {
        let preferences = defaults.resolve(&options);
        Self {
            state: EditorState::new(session, preferences.mode),
            preferences,
            workspace: Workspace {
                target: options.path,
            },
            logging,
        }
    }

    /// Inicializa o frontend e só então passa o estado a `Running` (B.02).
    ///
    /// Se o frontend falhar, o estado é encerrado sem confirmação, pois nada
    /// pôde ser editado.
    pub fn start(&mut self) -> Result<(), InitializationError> {
        if let Err(error) = self.preferences.presentation.initialize() {
            self.state
                .abort_startup()
                .map_err(InitializationError::State)?;
            return Err(error);
        }
        self.state.start().map_err(InitializationError::State)
    }
}
