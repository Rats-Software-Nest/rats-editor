use crate::{app::DocumentId, frontend::Presentation, modes::Region};
use std::{error::Error, fmt, io};

#[derive(Debug, PartialEq, Eq)]
pub enum ArgumentError {
    UnknownOption { position: usize },
    Conflict(&'static str),
    MissingValue(&'static str),
    InvalidKeymap,
    ExtraPath,
}

impl fmt::Display for ArgumentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOption { position } => {
                write!(f, "opção desconhecida no argumento {position}")
            }
            Self::Conflict(group) => write!(f, "opções de {group} conflitantes ou repetidas"),
            Self::MissingValue(option) => write!(f, "falta um valor para {option}"),
            Self::InvalidKeymap => f.write_str(
                "perfil inválido para --keymap (use classic, vim, helix, emacs ou custom)",
            ),
            Self::ExtraPath => f.write_str("informe apenas um caminho de abertura"),
        }
    }
}

impl Error for ArgumentError {}

#[derive(Debug, PartialEq, Eq)]
pub enum ConfigurationError {
    StateDirectoryUnavailable,
}

impl fmt::Display for ConfigurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StateDirectoryUnavailable => {
                f.write_str("defina XDG_STATE_HOME ou HOME com um caminho absoluto")
            }
        }
    }
}

impl Error for ConfigurationError {}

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

/// Categorias retornadas pelo bootstrap do executável.
#[derive(Debug)]
pub enum AppError {
    Arguments(ArgumentError),
    Configuration(ConfigurationError),
    Initialization(InitializationError),
    Execution(io::Error),
}

impl AppError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Arguments(_) => 2,
            Self::Configuration(_) | Self::Initialization(_) | Self::Execution(_) => 1,
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arguments(error) => write!(f, "{error}. Consulte rte --help."),
            Self::Configuration(error) => write!(f, "configuração de inicialização: {error}"),
            Self::Initialization(error) => write!(f, "inicialização: {error}"),
            Self::Execution(_) => f.write_str("falha ao escrever na saída padrão"),
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(match self {
            Self::Arguments(error) => error,
            Self::Configuration(error) => error,
            Self::Initialization(error) => error,
            Self::Execution(error) => error,
        })
    }
}
