//! Leitura e salvamento no disco (I.02 e I.03).

use rte_core::app::store::{DocumentStore, Expectation, FileStamp, Loaded, StoreError};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::UNIX_EPOCH,
};

/// Implementação de [`DocumentStore`] sobre o sistema de arquivos.
///
/// Salvar grava um arquivo temporário ao lado do destino, força a gravação no
/// disco e troca os dois por renomeação, então o arquivo nunca fica pela
/// metade. As permissões do arquivo original são mantidas, e um link simbólico
/// continua apontando para o mesmo alvo, que é onde o conteúdo é gravado.
#[derive(Debug, Default, Clone, Copy)]
pub struct FsStore;

impl FsStore {
    pub fn new() -> Self {
        Self
    }
}

/// Marca de versão: data de modificação em nanossegundos e tamanho.
pub fn stamp_of(metadata: &fs::Metadata) -> FileStamp {
    let modified = metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |duration| duration.as_nanos());
    FileStamp {
        modified,
        len: metadata.len(),
    }
}

/// Traduz um erro do sistema para o contrato, sem caminho nem mensagem.
pub fn store_error(error: &io::Error) -> StoreError {
    match error.kind() {
        io::ErrorKind::NotFound => StoreError::NotFound,
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
            StoreError::PermissionDenied
        }
        io::ErrorKind::InvalidData | io::ErrorKind::IsADirectory => StoreError::InvalidData,
        _ => StoreError::Other,
    }
}

impl DocumentStore for FsStore {
    fn read(&mut self, path: &Path) -> Result<Loaded, StoreError> {
        let metadata = fs::metadata(path).map_err(|e| store_error(&e))?;
        if !metadata.is_file() {
            return Err(StoreError::InvalidData);
        }
        let content = fs::read(path).map_err(|e| store_error(&e))?;
        // A marca vem depois da leitura para não esconder uma gravação feita
        // entre as duas chamadas.
        let stamp = fs::metadata(path).map_or_else(|_| stamp_of(&metadata), |m| stamp_of(&m));
        // Bytes que não são UTF-8 abrem somente leitura: salvar a conversão
        // com perdas corromperia o arquivo (decisão 4 do plano).
        let read_only =
            !writable(path, &metadata) || std::str::from_utf8(strip_bom(&content)).is_err();
        Ok(Loaded {
            content,
            stamp,
            read_only,
        })
    }

    fn write(
        &mut self,
        path: &Path,
        content: &[u8],
        expectation: Expectation,
    ) -> Result<FileStamp, StoreError> {
        let current = self.stamp(path)?;
        let allowed = match expectation {
            Expectation::Unchanged(stamp) => current == Some(stamp),
            Expectation::Absent => current.is_none(),
            Expectation::Any => true,
        };
        if !allowed {
            return Err(StoreError::Conflict(current));
        }
        let target = resolve_target(path).map_err(|e| store_error(&e))?;
        write_atomic(&target, content).map_err(|e| store_error(&e))?;
        let metadata = fs::metadata(&target).map_err(|e| store_error(&e))?;
        Ok(stamp_of(&metadata))
    }

    fn stamp(&mut self, path: &Path) -> Result<Option<FileStamp>, StoreError> {
        match fs::metadata(path) {
            Ok(metadata) => Ok(Some(stamp_of(&metadata))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(store_error(&error)),
        }
    }
}

fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// O arquivo pode ser aberto para escrita. Abrir em modo de acréscimo não
/// altera o conteúdo nem a data de modificação.
fn writable(path: &Path, metadata: &fs::Metadata) -> bool {
    !metadata.permissions().readonly() && OpenOptions::new().append(true).open(path).is_ok()
}

/// Destino real da gravação: o alvo de um link simbólico, ou o próprio caminho.
fn resolve_target(path: &Path) -> io::Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(path),
        _ => Ok(path.to_path_buf()),
    }
}

static TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Grava em um temporário no mesmo diretório e o renomeia sobre o destino.
pub fn write_atomic(target: &Path, content: &[u8]) -> io::Result<()> {
    let directory = target
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = target
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "caminho sem nome"))?;
    let permissions = fs::metadata(target).ok().map(|m| m.permissions());

    let (temporary, mut file) = loop {
        let mut candidate = std::ffi::OsString::from(".");
        candidate.push(name);
        candidate.push(format!(
            ".rte-{}-{}.tmp",
            std::process::id(),
            TEMPORARY.fetch_add(1, Ordering::Relaxed)
        ));
        let candidate = directory.join(candidate);
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(file) => break (candidate, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let result = (|| {
        file.write_all(content)?;
        if let Some(permissions) = permissions {
            file.set_permissions(permissions)?;
        }
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary, target)?;
        sync_directory(directory)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Garante que a renomeação chegou ao disco (Unix). Em outros sistemas, nada.
fn sync_directory(directory: &Path) -> io::Result<()> {
    if cfg!(unix) {
        File::open(directory)?.sync_all()
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_atomically_and_detects_conflicts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let mut store = FsStore::new();
        assert_eq!(store.read(&path), Err(StoreError::NotFound));
        assert_eq!(store.stamp(&path), Ok(None));

        let first = store.write(&path, b"um", Expectation::Absent).unwrap();
        assert_eq!(store.read(&path).unwrap().content, b"um");
        assert_eq!(
            store.write(&path, b"x", Expectation::Absent),
            Err(StoreError::Conflict(Some(first)))
        );

        fs::write(&path, b"outro programa").unwrap();
        let changed = store.stamp(&path).unwrap();
        assert_eq!(
            store.write(&path, b"dois", Expectation::Unchanged(first)),
            Err(StoreError::Conflict(changed))
        );
        assert_eq!(fs::read(&path).unwrap(), b"outro programa");
        let leftovers = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(leftovers, 1, "nenhum temporário sobra");
    }

    #[test]
    fn opens_invalid_utf8_read_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latin1.txt");
        fs::write(&path, b"caf\xE9").unwrap();
        assert!(FsStore.read(&path).unwrap().read_only);
        fs::write(&path, b"\xEF\xBB\xBFcaf\xC3\xA9").unwrap();
        assert!(!FsStore.read(&path).unwrap().read_only);
    }

    #[test]
    fn rejects_directories() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(FsStore.read(dir.path()), Err(StoreError::InvalidData));
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions_and_symlinks() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real.sh");
        fs::write(&real, b"#!/bin/sh\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o750)).unwrap();
        let link = dir.path().join("link.sh");
        symlink(&real, &link).unwrap();

        let mut store = FsStore::new();
        let loaded = store.read(&link).unwrap();
        store
            .write(&link, b"echo oi\n", Expectation::Unchanged(loaded.stamp))
            .unwrap();
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(fs::read(&real).unwrap(), b"echo oi\n");
        assert_eq!(
            fs::metadata(&real).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }

    #[cfg(unix)]
    #[test]
    fn reports_read_only_files() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ro.txt");
        fs::write(&path, b"x").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(FsStore.read(&path).unwrap().read_only);
    }
}
