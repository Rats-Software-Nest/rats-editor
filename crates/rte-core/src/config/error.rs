//! Erros das chaves de configuração.

use super::ValueKind;
use crate::error::ErrorCode;
use crate::modes::Region;
use std::{error::Error, fmt};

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
