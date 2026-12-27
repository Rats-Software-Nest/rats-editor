//! Fatos do disco para a política de acesso (H.04 e H.05).

use rte_core::security::FileFacts;
use std::{fs, io, path::Path};

/// Tamanho e caminho resolvido de um arquivo, para
/// [`rte_core::security::AccessPolicy::check_open`].
pub fn file_facts(path: &Path) -> io::Result<FileFacts> {
    let resolved = fs::canonicalize(path)?;
    let size = fs::metadata(&resolved)?.len();
    Ok(FileFacts { size, resolved })
}

/// Caminho resolvido de um destino de salvamento, que pode ainda não existir:
/// resolve o diretório e junta o nome.
pub fn resolved_target(path: &Path) -> io::Result<std::path::PathBuf> {
    match fs::canonicalize(path) {
        Ok(resolved) => Ok(resolved),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let name = path
                .file_name()
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "caminho sem nome"))?;
            let parent = path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            Ok(fs::canonicalize(parent)?.join(name))
        }
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rte_core::{
        config::SecuritySettings,
        security::{AccessConcern, AccessDecision, AccessDenial, AccessPolicy},
    };

    #[cfg(unix)]
    #[test]
    fn policy_blocks_symlink_escape_and_asks_for_large_files() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("segredo"), "x").unwrap();
        let project = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), project.path().join("fora")).unwrap();
        fs::write(
            project.path().join("grande.bin"),
            vec![0u8; 2 * 1024 * 1024],
        )
        .unwrap();

        let root = crate::platform::workspace::workspace_root(project.path()).unwrap();
        let settings = SecuritySettings {
            large_file_limit_mib: 1,
            ..SecuritySettings::default()
        };
        let policy = AccessPolicy::new(&settings, Some(&root));

        let escape = project.path().join("fora/segredo");
        assert_eq!(
            policy.check_open(&escape, &file_facts(&escape).unwrap()),
            AccessDecision::Deny(AccessDenial::ExternalSymlink)
        );
        let large = project.path().join("grande.bin");
        assert!(matches!(
            policy.check_open(&large, &file_facts(&large).unwrap()),
            AccessDecision::Confirm(AccessConcern::LargeFile { .. })
        ));
        let new = project.path().join("fora/novo.txt");
        assert_eq!(
            policy.check_save(&new, &resolved_target(&new).unwrap()),
            AccessDecision::Deny(AccessDenial::ExternalSymlink)
        );
    }
}
