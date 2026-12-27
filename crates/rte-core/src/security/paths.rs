//! Validação e exibição segura de caminhos (H.05, H.06).

use crate::security::PathError;
use std::path::{Component, Path};

pub use crate::paths::display;
pub(crate) use crate::paths::needs_escape;

/// Limite de bytes de um caminho inteiro, como `PATH_MAX` no Linux.
pub const MAX_PATH_BYTES: usize = 4096;
/// Limite de bytes de um componente, como `NAME_MAX` no Linux.
pub const MAX_COMPONENT_BYTES: usize = 255;

/// Confere se um caminho pode ser entregue ao sistema de arquivos.
///
/// O caminho precisa ser absoluto, não pode conter byte nulo e precisa caber nos
/// limites do Linux. Bytes que não são UTF-8 são aceitos: nomes de arquivo no
/// Linux são sequências de bytes e o editor os preserva.
pub fn validate(path: &Path) -> Result<(), PathError> {
    let bytes = path.as_os_str().as_encoded_bytes();
    if bytes.contains(&0) {
        return Err(PathError::ContainsNul);
    }
    if !path.is_absolute() {
        return Err(PathError::Relative);
    }
    if bytes.len() > MAX_PATH_BYTES {
        return Err(PathError::TooLong);
    }
    let long_component = path.components().any(|component| {
        matches!(component, Component::Normal(name)
            if name.as_encoded_bytes().len() > MAX_COMPONENT_BYTES)
    });
    if long_component {
        return Err(PathError::ComponentTooLong);
    }
    Ok(())
}
