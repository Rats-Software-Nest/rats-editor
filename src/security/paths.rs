//! Validação e exibição segura de caminhos (H.05, H.06).

use crate::error::PathError;
use std::{
    fmt::Write as _,
    path::{Component, Path},
};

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

/// Texto de um caminho para mostrar ao usuário ou registrar em log.
///
/// Diferente de `to_string_lossy`, nada é perdido: bytes que não são UTF-8
/// aparecem como `\xNN`, e caracteres de controle (quebras de linha, escapes de
/// terminal) aparecem como `\u{NN}`, para que um nome de arquivo não forje
/// linhas de log nem comandos de terminal. A barra invertida vira `\\`.
pub fn display(path: &Path) -> String {
    let mut text = String::new();
    for chunk in path.as_os_str().as_encoded_bytes().utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\\' => text.push_str("\\\\"),
                c if c.is_control() => {
                    let _ = write!(text, "\\u{{{:x}}}", c as u32);
                }
                c => text.push(c),
            }
        }
        for byte in chunk.invalid() {
            let _ = write!(text, "\\x{byte:02x}");
        }
    }
    text
}
