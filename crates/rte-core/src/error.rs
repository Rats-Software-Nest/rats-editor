//! Erros transversais e o contrato de códigos estáveis (H.01).
//!
//! Cada módulo define os próprios erros e implementa [`ErrorCode`]. Aqui ficam
//! só o trait e os erros que não pertencem a nenhum módulo do domínio, para
//! que este módulo não dependa de nenhum outro.

use std::{error::Error, fmt};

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
