use crate::{
    app::DocumentId,
    config::ValueKind,
    frontend::Presentation,
    modes::Region,
    ui::{GroupId, PanelId},
};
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
    LogDirectoryNotAbsolute,
}

impl fmt::Display for ConfigurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StateDirectoryUnavailable => {
                f.write_str("defina XDG_STATE_HOME ou HOME com um caminho absoluto")
            }
            Self::LogDirectoryNotAbsolute => {
                f.write_str("logging.directory precisa ser um caminho absoluto")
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

/// Valor recusado por uma chave de configuração (F.11).
///
/// As mensagens nunca repetem o valor recusado, que pode conter caminhos ou
/// outros dados do usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingError {
    UnknownKey,
    WrongType(ValueKind),
    OutOfRange {
        min: i64,
        max: i64,
    },
    UnknownChoice,
    InvalidIdentifier,
    InvalidText,
    NotAbsolute,
    TooMany {
        max: usize,
    },
    Duplicate,
    RegionLocked(Region),
    /// Chave que só a configuração do usuário pode alterar.
    UserOnly,
}

impl fmt::Display for SettingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownKey => f.write_str("chave desconhecida"),
            Self::WrongType(kind) => {
                let expected = match kind {
                    ValueKind::Bool => "verdadeiro ou falso",
                    ValueKind::Integer { .. } => "um número inteiro",
                    ValueKind::Choice => "um identificador da lista de opções",
                    ValueKind::Text => "um texto",
                    ValueKind::Path => "um caminho",
                    ValueKind::Integers { .. } => "uma lista de números inteiros",
                };
                write!(f, "tipo inválido: esperado {expected}")
            }
            Self::OutOfRange { min, max } => write!(f, "fora do intervalo {min} a {max}"),
            Self::UnknownChoice => f.write_str("opção desconhecida"),
            Self::InvalidIdentifier => {
                f.write_str("identificador inválido (use a-z, 0-9 e hífen, começando por letra)")
            }
            Self::InvalidText => f.write_str("texto vazio, longo demais ou com controle"),
            Self::NotAbsolute => f.write_str("o caminho precisa ser absoluto"),
            Self::TooMany { max } => write!(f, "no máximo {max} valores"),
            Self::Duplicate => f.write_str("valor repetido"),
            Self::RegionLocked(region) => {
                write!(f, "a região {} não pode ser ocultada", region.id())
            }
            Self::UserOnly => f.write_str("só a configuração do usuário altera esta chave"),
        }
    }
}

impl Error for SettingError {}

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

/// Código estável de um erro, para diagnósticos e logs (H.01).
///
/// O código identifica a categoria sem repetir dados do usuário. Ele segue o
/// formato `área.motivo` usado nos eventos do `rats-logging`.
pub trait ErrorCode {
    fn code(&self) -> &'static str;
}

impl ErrorCode for ArgumentError {
    fn code(&self) -> &'static str {
        match self {
            Self::UnknownOption { .. } => "argument.unknown-option",
            Self::Conflict(_) => "argument.conflict",
            Self::MissingValue(_) => "argument.missing-value",
            Self::InvalidKeymap => "argument.invalid-keymap",
            Self::ExtraPath => "argument.extra-path",
        }
    }
}

impl ErrorCode for ConfigurationError {
    fn code(&self) -> &'static str {
        match self {
            Self::StateDirectoryUnavailable => "configuration.state-directory-unavailable",
            Self::LogDirectoryNotAbsolute => "configuration.log-directory-not-absolute",
        }
    }
}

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

impl ErrorCode for AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::Arguments(error) => error.code(),
            Self::Configuration(error) => error.code(),
            Self::Initialization(error) => error.code(),
            Self::Execution(_) => "app.output-failed",
        }
    }
}

impl ErrorCode for SettingError {
    fn code(&self) -> &'static str {
        match self {
            Self::UnknownKey => "setting.unknown-key",
            Self::WrongType(_) => "setting.wrong-type",
            Self::OutOfRange { .. } => "setting.out-of-range",
            Self::UnknownChoice => "setting.unknown-choice",
            Self::InvalidIdentifier => "setting.invalid-identifier",
            Self::InvalidText => "setting.invalid-text",
            Self::NotAbsolute => "setting.not-absolute",
            Self::TooMany { .. } => "setting.too-many",
            Self::Duplicate => "setting.duplicate",
            Self::RegionLocked(_) => "setting.region-locked",
            Self::UserOnly => "setting.user-only",
        }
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

impl ErrorCode for crate::commands::CommandError {
    fn code(&self) -> &'static str {
        match self {
            Self::UnknownCommand(_) => "command.unknown",
            Self::Unavailable(..) => "command.unavailable",
            Self::MissingArgument(..) => "command.missing-argument",
            Self::WrongArgumentKind(..) => "command.wrong-argument-kind",
            Self::TooManyArguments(_) => "command.too-many-arguments",
            Self::State(error) => error.code(),
        }
    }
}

impl ErrorCode for crate::app::store::StoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "store.not-found",
            Self::PermissionDenied => "store.permission-denied",
            Self::InvalidData => "store.invalid-data",
            Self::Conflict(_) => "store.conflict",
            Self::Other => "store.other",
        }
    }
}

/// Caminho que não pode ser entregue ao sistema de arquivos (H.05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathError {
    Relative,
    ContainsNul,
    TooLong,
    ComponentTooLong,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Relative => "o caminho precisa ser absoluto",
            Self::ContainsNul => "o caminho contém um byte nulo",
            Self::TooLong => "o caminho passa de 4096 bytes",
            Self::ComponentTooLong => "um nome do caminho passa de 255 bytes",
        })
    }
}

impl Error for PathError {}

impl ErrorCode for PathError {
    fn code(&self) -> &'static str {
        match self {
            Self::Relative => "path.relative",
            Self::ContainsNul => "path.contains-nul",
            Self::TooLong => "path.too-long",
            Self::ComponentTooLong => "path.component-too-long",
        }
    }
}

/// Resposta a um pedido de autorização que não existe mais (H.08).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorizationError {
    /// O pedido já foi respondido, cancelado ou nunca existiu.
    UnknownRequest,
}

impl fmt::Display for AuthorizationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("o pedido de autorização não está mais pendente")
    }
}

impl Error for AuthorizationError {}

impl ErrorCode for AuthorizationError {
    fn code(&self) -> &'static str {
        "authorization.unknown-request"
    }
}
