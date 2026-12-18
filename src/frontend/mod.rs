use crate::error::InitializationError;

/// Frontend solicitado para apresentar o estado da aplicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    Tui,
    Gui,
}

impl Presentation {
    pub(crate) fn initialize(self) -> Result<(), InitializationError> {
        Err(InitializationError::FrontendUnavailable(self))
    }
}
