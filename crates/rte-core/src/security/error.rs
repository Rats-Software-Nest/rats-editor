//! Erros de caminhos e de autorização.

use crate::error::ErrorCode;
use std::{error::Error, fmt};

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
