//! Operações sobre caminhos que não acessam o sistema de arquivos.
//!
//! Normalização lexical, nome final e exibição sem perdas ficam aqui, abaixo de
//! [`app`](crate::app) e de [`security`](crate::security), para que os dois
//! usem as mesmas regras sem depender um do outro.

use std::{
    ffi::OsString,
    fmt::Write as _,
    path::{Component, Path, PathBuf},
};

/// Normaliza um caminho sem acessar o sistema de arquivos.
///
/// Remove componentes `.` e resolve `..` contra o componente anterior. A
/// normalização é lexical: links simbólicos não são seguidos, então dois
/// caminhos que chegam ao mesmo arquivo por links diferentes continuam
/// distintos. Caminhos relativos não são completados com o diretório atual;
/// quem abre deve informar caminhos absolutos para que duplicatas sejam
/// reconhecidas entre formas relativas e absolutas.
pub fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                // `..` na raiz continua na raiz.
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => parts.push(component),
            },
            _ => parts.push(component),
        }
    }
    if parts.is_empty() {
        return PathBuf::from(".");
    }
    parts.iter().collect()
}

/// Nome do arquivo, ou o caminho inteiro quando não há nome final.
pub fn file_name(path: &Path) -> OsString {
    path.file_name()
        .map_or_else(|| path.as_os_str().to_owned(), ToOwned::to_owned)
}

/// Texto de um caminho para mostrar ao usuário ou registrar em log.
///
/// Diferente de `to_string_lossy`, nada é perdido: bytes que não são UTF-8
/// aparecem como `\xNN`, e caracteres de controle (quebras de linha, escapes de
/// terminal), de direção de texto e de largura zero aparecem como `\u{NN}`,
/// para que um nome de arquivo não forje linhas de log, comandos de terminal
/// nem uma extensão falsa. A barra invertida vira `\\`.
pub fn display(path: &Path) -> String {
    let mut text = String::new();
    for chunk in path.as_os_str().as_encoded_bytes().utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '\\' => text.push_str("\\\\"),
                c if needs_escape(c) => {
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

/// Caracteres que podem esconder ou reordenar o texto exibido: controles,
/// marcas e isolamentos de direção, e caracteres de largura zero.
pub(crate) fn needs_escape(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}'
        )
}
