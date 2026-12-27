//! Sessão e recentes gravados no diretório de estado (I.08 e I.09).
//!
//! Os arquivos são TOML gravados pelo `rats-config` (substituição atômica).
//! Ler é tolerante: um arquivo ausente, ilegível ou de versão desconhecida vale
//! como sessão vazia, e entradas inválidas são descartadas uma a uma. Caminhos
//! que não são UTF-8 não cabem em TOML e ficam de fora.

use rte_core::{
    app::{RECENT_LIMIT, SessionSnapshot},
    modes::{LayoutOverride, Mode, Region},
};
use std::{
    io,
    path::{Path, PathBuf},
};
use toml::{Table, Value};

/// Versão do formato dos dois arquivos.
pub const FORMAT_VERSION: i64 = 1;

/// Grava o snapshot. Índices de ativo e de fixadas são recalculados depois de
/// tirar os caminhos que não são UTF-8.
pub fn save_session(path: &Path, snapshot: &SessionSnapshot) -> io::Result<()> {
    let mut kept = Vec::new();
    let mut remap = vec![None; snapshot.documents.len()];
    for (index, document) in snapshot.documents.iter().enumerate() {
        if let Some(text) = document.to_str() {
            remap[index] = Some(kept.len() as i64);
            kept.push(Value::String(text.to_owned()));
        }
    }
    let mut table = Table::new();
    table.insert("version".into(), Value::Integer(FORMAT_VERSION));
    if let Some(mode) = snapshot.mode {
        table.insert("mode".into(), Value::String(mode.info().id.into()));
    }
    table.insert("documents".into(), Value::Array(kept));
    if let Some(active) = snapshot
        .active
        .and_then(|i| remap.get(i).copied().flatten())
    {
        table.insert("active".into(), Value::Integer(active));
    }
    let pinned = snapshot
        .pinned
        .iter()
        .filter_map(|&i| remap.get(i).copied().flatten())
        .map(Value::Integer)
        .collect();
    table.insert("pinned".into(), Value::Array(pinned));
    let layouts = snapshot
        .layouts
        .iter()
        .map(|layout| {
            let mut entry = Table::new();
            entry.insert("mode".into(), Value::String(layout.mode.info().id.into()));
            entry.insert("region".into(), Value::String(layout.region.id().into()));
            entry.insert("visible".into(), Value::Boolean(layout.visible));
            Value::Table(entry)
        })
        .collect();
    table.insert("layout".into(), Value::Array(layouts));
    rats_config::save(path, &table)
}

/// Lê o snapshot gravado por [`save_session`].
pub fn load_session(path: &Path) -> SessionSnapshot {
    let Some(table) = read_versioned(path) else {
        return SessionSnapshot::default();
    };
    let documents: Vec<PathBuf> = strings(table.get("documents")).map(PathBuf::from).collect();
    let index = |value: &Value| {
        value
            .as_integer()
            .and_then(|i| usize::try_from(i).ok())
            .filter(|&i| i < documents.len())
    };
    let layouts = table
        .get("layout")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            let entry = entry.as_table()?;
            Some(LayoutOverride {
                mode: Mode::from_id(entry.get("mode")?.as_str()?)?,
                region: Region::from_id(entry.get("region")?.as_str()?)?,
                visible: entry.get("visible")?.as_bool()?,
            })
        })
        .collect();
    SessionSnapshot {
        mode: table
            .get("mode")
            .and_then(Value::as_str)
            .and_then(Mode::from_id),
        active: table.get("active").and_then(index),
        pinned: table
            .get("pinned")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(index)
            .collect(),
        layouts,
        documents,
    }
}

/// Grava a lista de recentes, mais recente primeiro.
pub fn save_recent(path: &Path, recent: &[PathBuf]) -> io::Result<()> {
    let mut table = Table::new();
    table.insert("version".into(), Value::Integer(FORMAT_VERSION));
    let paths = recent
        .iter()
        .filter_map(|path| path.to_str())
        .take(RECENT_LIMIT)
        .map(|text| Value::String(text.to_owned()))
        .collect();
    table.insert("paths".into(), Value::Array(paths));
    rats_config::save(path, &table)
}

/// Lê a lista gravada por [`save_recent`]. Só caminhos absolutos são aceitos.
pub fn load_recent(path: &Path) -> Vec<PathBuf> {
    let Some(table) = read_versioned(path) else {
        return Vec::new();
    };
    strings(table.get("paths"))
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .take(RECENT_LIMIT)
        .collect()
}

fn read_versioned(path: &Path) -> Option<Table> {
    let table = super::settings_files::read_table(path).ok()?;
    (table.get("version").and_then(Value::as_integer) == Some(FORMAT_VERSION)).then_some(table)
}

fn strings(value: Option<&Value>) -> impl Iterator<Item = &str> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("state/session.toml");
        let snapshot = SessionSnapshot {
            mode: Some(Mode::Development),
            documents: vec!["/p/a.rs".into(), "/p/b.rs".into()],
            active: Some(1),
            layouts: vec![LayoutOverride {
                mode: Mode::Development,
                region: Region::BottomPanel,
                visible: true,
            }],
            pinned: vec![0],
        };
        save_session(&path, &snapshot).unwrap();
        assert_eq!(load_session(&path), snapshot);
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_are_dropped_and_indices_remapped() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.toml");
        let snapshot = SessionSnapshot {
            documents: vec![
                PathBuf::from(OsStr::from_bytes(b"/p/\xFF.txt")),
                "/p/b.rs".into(),
            ],
            active: Some(1),
            pinned: vec![0, 1],
            ..SessionSnapshot::default()
        };
        save_session(&path, &snapshot).unwrap();
        let loaded = load_session(&path);
        assert_eq!(loaded.documents, vec![PathBuf::from("/p/b.rs")]);
        assert_eq!(loaded.active, Some(0));
        assert_eq!(loaded.pinned, vec![0]);
    }

    #[test]
    fn tolerates_missing_invalid_and_foreign_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.toml");
        assert_eq!(load_session(&path), SessionSnapshot::default());
        std::fs::write(&path, "version = 1\nmode = \"nada\"\nactive = 9\ndocuments = [\"/a\", 3]\npinned = [-1, 0]\n[[layout]]\nmode = \"dev\"\n").unwrap();
        let loaded = load_session(&path);
        assert_eq!(loaded.mode, None);
        assert_eq!(loaded.documents, vec![PathBuf::from("/a")]);
        assert_eq!(loaded.active, None);
        assert_eq!(loaded.pinned, vec![0]);
        assert!(loaded.layouts.is_empty());
        std::fs::write(&path, "version = 2\ndocuments = [\"/a\"]\n").unwrap();
        assert_eq!(load_session(&path), SessionSnapshot::default());
        std::fs::write(&path, "não é toml").unwrap();
        assert_eq!(load_session(&path), SessionSnapshot::default());
    }

    #[test]
    fn recent_round_trips_absolute_paths() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recent.toml");
        save_recent(&path, &["/a".into(), "relativo".into(), "/b".into()]).unwrap();
        assert_eq!(
            load_recent(&path),
            vec![PathBuf::from("/a"), PathBuf::from("/b")]
        );
    }
}
