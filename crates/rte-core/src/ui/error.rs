//! Erros da interface lógica.

use super::{GroupId, PanelId};
use crate::{
    app::{DocumentId, StateError},
    error::ErrorCode,
};
use std::{error::Error, fmt};

/// Operação recusada pela interface lógica (Frente G). Nenhum erro altera a
/// interface nem o estado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiError {
    /// O modo corrente não oferece a ferramenta do painel.
    PanelUnavailable(PanelId),
    /// O painel não está visível, então não pode receber o foco.
    PanelHidden(PanelId),
    UnknownGroup(GroupId),
    /// O documento não está no grupo indicado.
    NotInGroup(DocumentId, GroupId),
    /// O último grupo de editores não pode ser fechado.
    LastGroup,
    /// Não há mensagem informativa na frente (uma confirmação pendente vem antes).
    NoMessage,
    State(StateError),
}

impl fmt::Display for UiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PanelUnavailable(panel) => {
                write!(f, "o painel {} não existe neste modo", panel.info().name)
            }
            Self::PanelHidden(panel) => write!(f, "o painel {} está oculto", panel.info().name),
            Self::UnknownGroup(id) => write!(f, "{id} não existe"),
            Self::NotInGroup(document, group) => write!(f, "{document} não está no {group}"),
            Self::LastGroup => f.write_str("o último grupo de editores não pode ser fechado"),
            Self::NoMessage => f.write_str("não há mensagem para fechar"),
            Self::State(error) => error.fmt(f),
        }
    }
}

impl Error for UiError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::State(error) => Some(error),
            _ => None,
        }
    }
}

impl From<StateError> for UiError {
    fn from(error: StateError) -> Self {
        Self::State(error)
    }
}

impl ErrorCode for UiError {
    fn code(&self) -> &'static str {
        match self {
            Self::PanelUnavailable(_) => "ui.panel-unavailable",
            Self::PanelHidden(_) => "ui.panel-hidden",
            Self::UnknownGroup(_) => "ui.unknown-group",
            Self::NotInGroup(..) => "ui.not-in-group",
            Self::LastGroup => "ui.last-group",
            Self::NoMessage => "ui.no-message",
            Self::State(error) => error.code(),
        }
    }
}
