use crate::frontend::Presentation;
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
        }
    }
}

impl Error for InitializationError {}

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
