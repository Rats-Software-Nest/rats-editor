//! Substituição em arquivos fechados (Frente L, L.4).
//!
//! A busca no projeto ([`super::project_search`]) guarda a marca de cada
//! arquivo quando o leu. Aqui o arquivo é lido de novo pelo
//! [`DocumentStore`]; se a marca mudou, ele foi alterado depois da busca e
//! fica de fora. Senão, todos os resultados de `pattern` são trocados e o
//! arquivo é gravado com a mesma checagem de conflito do salvar
//! ([`Expectation::Unchanged`]), preservando a marca de ordem de bytes.
//! Documentos abertos no editor não passam por aqui: recebem a troca no
//! texto, com desfazer.

use super::encoding;
use rte_core::app::store::{DocumentStore, Expectation, FileStamp, StoreError};
use rte_text::{LineEnding, Pattern, line_ending};
use std::{fs, path::Path};

/// Por que um arquivo ficou de fora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Skipped {
    /// Mudou (ou foi apagado) depois da busca.
    Changed,
    /// Sem permissão de escrita, ou virou um link simbólico.
    ReadOnly,
    /// Deixou de ser UTF-8 válido.
    NotText,
    /// Falha de leitura ou gravação.
    Failed,
}

/// Troca os resultados de `pattern` no arquivo `path`, se ele ainda estiver
/// como na busca (`searched`). Devolve quantos foram trocados (0 não grava).
pub fn replace_in_file(
    store: &mut dyn DocumentStore,
    path: &Path,
    searched: FileStamp,
    pattern: &Pattern,
    replacement: &str,
) -> Result<usize, Skipped> {
    // A busca não segue links; um link que apareceu depois também não.
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => return Err(Skipped::ReadOnly),
        Ok(_) => {}
        Err(_) => return Err(Skipped::Changed),
    }
    let loaded = store.read(path).map_err(skipped)?;
    if loaded.stamp != searched {
        return Err(Skipped::Changed);
    }
    if loaded.read_only {
        return Err(Skipped::ReadOnly);
    }
    let decoded = encoding::decode(&loaded.content);
    if !decoded.is_editable() {
        return Err(Skipped::NotText);
    }
    // Como no editor, a troca vê só `\n`, e o fim de linha original volta
    // na gravação. Um arquivo com fins de linha misturados é trocado como
    // está, para não unificá-los.
    let detected = line_ending::detect(&decoded.text, LineEnding::Lf);
    let (text, count) = if detected.mixed {
        pattern.replace_all(&decoded.text, replacement)
    } else {
        let (text, count) =
            pattern.replace_all(&line_ending::normalize(&decoded.text), replacement);
        (line_ending::apply(&text, detected.line_ending), count)
    };
    if count == 0 {
        return Ok(0);
    }
    store
        .write(
            path,
            &encoding::encode(&text, decoded.bom),
            Expectation::Unchanged(loaded.stamp),
        )
        .map_err(skipped)?;
    Ok(count)
}

fn skipped(error: StoreError) -> Skipped {
    match error {
        StoreError::NotFound | StoreError::Conflict(_) => Skipped::Changed,
        StoreError::PermissionDenied => Skipped::ReadOnly,
        StoreError::InvalidData => Skipped::NotText,
        StoreError::Other => Skipped::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::fs_store::FsStore;
    use rte_text::SearchOptions;

    fn stamp(store: &mut FsStore, path: &Path) -> FileStamp {
        store.stamp(path).unwrap().unwrap()
    }

    #[test]
    fn replaces_and_keeps_the_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "\u{feff}gato e gato\r\n").unwrap();
        let mut store = FsStore::new();
        let before = stamp(&mut store, &path);
        let pattern = Pattern::literal("gato", SearchOptions::default());
        let count = replace_in_file(&mut store, &path, before, &pattern, "rato").unwrap();
        assert_eq!(count, 2);
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "\u{feff}rato e rato\r\n"
        );
    }

    #[test]
    fn refuses_a_file_changed_after_the_search() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "gato\n").unwrap();
        let mut store = FsStore::new();
        let before = stamp(&mut store, &path);
        fs::write(&path, "gato gato gato\n").unwrap();
        let pattern = Pattern::literal("gato", SearchOptions::default());
        assert_eq!(
            replace_in_file(&mut store, &path, before, &pattern, "rato"),
            Err(Skipped::Changed)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "gato gato gato\n");
        fs::remove_file(&path).unwrap();
        assert_eq!(
            replace_in_file(&mut store, &path, before, &pattern, "rato"),
            Err(Skipped::Changed)
        );
    }

    #[cfg(unix)]
    #[test]
    fn refuses_a_symlink() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("fora.txt");
        fs::write(&target, "gato\n").unwrap();
        let link = dir.path().join("link.txt");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut store = FsStore::new();
        let before = stamp(&mut store, &link);
        let pattern = Pattern::literal("gato", SearchOptions::default());
        assert_eq!(
            replace_in_file(&mut store, &link, before, &pattern, "rato"),
            Err(Skipped::ReadOnly)
        );
        assert_eq!(fs::read_to_string(&target).unwrap(), "gato\n");
    }

    #[test]
    fn keeps_crlf_with_end_of_line_regex() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "a  \r\nb\r\n").unwrap();
        let mut store = FsStore::new();
        let before = stamp(&mut store, &path);
        let pattern = Pattern::regex(r"[ \t]+$", SearchOptions::default()).unwrap();
        assert_eq!(
            replace_in_file(&mut store, &path, before, &pattern, ""),
            Ok(1)
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "a\r\nb\r\n");
    }
}
