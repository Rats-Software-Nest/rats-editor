//! Erros do estado da aplicação e da inicialização.

use super::DocumentId;
use crate::{error::ErrorCode, frontend::Presentation, modes::Region};
use std::{error::Error, fmt};

#[derive(Debug, PartialEq, Eq)]
pub enum InitializationError {
    FrontendUnavailable(Presentation),
    State(StateError),
}

impl fmt::Display for InitializationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FrontendUnavailable(frontend) => {
                let name = match frontend {
                    Presentation::Tui => "TUI",
                    Presentation::Gui => "GUI",
                };
                write!(f, "o frontend {name} ainda não está disponível")
            }
            Self::State(error) => write!(f, "estado da aplicação: {error}"),
        }
    }
}

impl Error for InitializationError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::FrontendUnavailable(_) => None,
            Self::State(error) => Some(error),
        }
    }
}

/// Transição recusada pelo estado central. O estado permanece inalterado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateError {
    /// A aplicação já foi encerrada.
    Closed,
    /// A inicialização já foi concluída.
    AlreadyRunning,
    UnknownDocument(DocumentId),
    /// A mudança de carregamento não parte do estado exigido.
    InvalidLoadTransition(DocumentId),
    /// O documento ainda não foi carregado ou falhou.
    DocumentNotReady(DocumentId),
    /// O salvamento informa uma revisão que ainda não existe.
    FutureRevision(DocumentId),
    /// Não há confirmação pendente com esse token.
    NoPendingConfirmation,
    /// Os documentos afetados mudaram depois do pedido de confirmação.
    StaleConfirmation,
    /// A região não pode ser ocultada.
    RegionLocked(Region),
    /// O caminho já está aberto nesse documento.
    AlreadyOpen(DocumentId),
    /// A operação exige um documento com caminho.
    Untitled(DocumentId),
    /// O arquivo é somente leitura.
    ReadOnly(DocumentId),
    /// Não há mudança externa registrada no documento.
    NoExternalChange(DocumentId),
    /// O arquivo foi apagado fora do editor e não pode ser recarregado.
    FileDeleted(DocumentId),
}

impl fmt::Display for StateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("a aplicação já foi encerrada"),
            Self::AlreadyRunning => f.write_str("a inicialização já foi concluída"),
            Self::UnknownDocument(id) => write!(f, "{id} não está aberto"),
            Self::InvalidLoadTransition(id) => {
                write!(f, "transição de carregamento inválida para {id}")
            }
            Self::DocumentNotReady(id) => write!(f, "{id} ainda não está pronto"),
            Self::FutureRevision(id) => write!(f, "revisão inexistente informada para {id}"),
            Self::NoPendingConfirmation => f.write_str("não há confirmação pendente"),
            Self::StaleConfirmation => {
                f.write_str("os documentos mudaram desde o pedido de confirmação")
            }
            Self::RegionLocked(region) => {
                write!(f, "a região {} não pode ser ocultada", region.id())
            }
            Self::AlreadyOpen(id) => write!(f, "o caminho já está aberto em {id}"),
            Self::Untitled(id) => write!(f, "{id} ainda não tem caminho"),
            Self::ReadOnly(id) => write!(f, "{id} é somente leitura"),
            Self::NoExternalChange(id) => write!(f, "{id} não tem mudança externa pendente"),
            Self::FileDeleted(id) => write!(f, "o arquivo de {id} foi apagado fora do editor"),
        }
    }
}

impl Error for StateError {}

impl ErrorCode for InitializationError {
    fn code(&self) -> &'static str {
        match self {
            Self::FrontendUnavailable(_) => "initialization.frontend-unavailable",
            Self::State(error) => error.code(),
        }
    }
}

impl ErrorCode for StateError {
    fn code(&self) -> &'static str {
        match self {
            Self::Closed => "state.closed",
            Self::AlreadyRunning => "state.already-running",
            Self::UnknownDocument(_) => "state.unknown-document",
            Self::InvalidLoadTransition(_) => "state.invalid-load-transition",
            Self::DocumentNotReady(_) => "state.document-not-ready",
            Self::FutureRevision(_) => "state.future-revision",
            Self::NoPendingConfirmation => "state.no-pending-confirmation",
            Self::StaleConfirmation => "state.stale-confirmation",
            Self::RegionLocked(_) => "state.region-locked",
            Self::AlreadyOpen(_) => "state.already-open",
            Self::Untitled(_) => "state.untitled",
            Self::ReadOnly(_) => "state.read-only",
            Self::NoExternalChange(_) => "state.no-external-change",
            Self::FileDeleted(_) => "state.file-deleted",
        }
    }
}
