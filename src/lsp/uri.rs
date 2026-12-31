//! URIs `file://` do LSP (N.1).

use std::{
    ffi::OsStr,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// URI de um caminho absoluto, com os bytes fora do conjunto seguro
/// codificados em `%XX`.
pub fn from_path(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// Caminho de uma URI `file://` local. Outros esquemas e hosts ficam de fora.
pub fn to_path(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if !rest.starts_with('/') {
        return None;
    }
    let raw = rest.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw[index] == b'%' {
            let hex = std::str::from_utf8(raw.get(index + 1..index + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            index += 3;
        } else {
            bytes.push(raw[index]);
            index += 1;
        }
    }
    if bytes.contains(&0) {
        return None;
    }
    Some(PathBuf::from(OsStr::from_bytes(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_unusual_paths() {
        let path = PathBuf::from(OsStr::from_bytes(b"/tmp/m\xc3\xa9 dir/a#b?%\xff.rs"));
        let uri = from_path(&path);
        assert_eq!(uri, "file:///tmp/m%C3%A9%20dir/a%23b%3F%25%FF.rs");
        assert_eq!(to_path(&uri), Some(path));
        assert_eq!(to_path("file://localhost/x"), Some(PathBuf::from("/x")));
        assert_eq!(to_path("file://host/x"), None);
        assert_eq!(to_path("https://x/y"), None);
        assert_eq!(to_path("file:///a%2"), None);
        assert_eq!(to_path("file:///a%00b"), None);
    }
}
