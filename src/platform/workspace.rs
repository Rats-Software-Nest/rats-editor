//! Raiz do workspace e listagem para o explorador (I.06).

use rte_core::{
    security::WorkspaceRoot,
    ui::{Entry, EntryKind},
};
use std::{
    collections::VecDeque,
    fs, io,
    path::{Path, PathBuf},
};

/// Marcadores que identificam a raiz de um projeto, em ordem de preferência
/// dentro do mesmo diretório.
pub const ROOT_MARKERS: [&str; 2] = [".rats", ".git"];

/// Diretórios nunca listados: são internos de ferramentas e muito grandes.
pub const SKIPPED: [&str; 1] = [".git"];

/// Procura a raiz a partir de `start` (arquivo ou diretório, que pode ainda
/// não existir), subindo até o primeiro diretório que contenha um dos
/// [`ROOT_MARKERS`]. Sem marcador, um diretório aberto diretamente é a raiz; um
/// arquivo solto não tem workspace.
///
/// A raiz volta absoluta mas sem resolver links, com o prefixo que o usuário
/// usou: é ela que a política de acesso compara com os caminhos dos documentos
/// para barrar links que saem do projeto.
pub fn find_root(start: &Path) -> Option<PathBuf> {
    let start = std::path::absolute(start).ok()?;
    let is_dir = start.is_dir();
    let first = if is_dir {
        start.as_path()
    } else {
        start.parent()?
    };
    first
        .ancestors()
        .find(|dir| ROOT_MARKERS.iter().any(|marker| dir.join(marker).exists()))
        .map(Path::to_path_buf)
        .or_else(|| is_dir.then_some(start))
}

/// Raiz no formato da política de acesso: o caminho como foi dado e o resolvido.
pub fn workspace_root(path: &Path) -> io::Result<WorkspaceRoot> {
    Ok(WorkspaceRoot {
        path: std::path::absolute(path)?,
        resolved: fs::canonicalize(path)?,
    })
}

/// Limites da listagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListLimits {
    pub max_entries: usize,
    pub max_depth: usize,
}

impl Default for ListLimits {
    fn default() -> Self {
        Self {
            max_entries: 20_000,
            max_depth: 32,
        }
    }
}

/// Resultado de [`list`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listing {
    /// Entradas relativas à raiz, em largura e em ordem de nome dentro de cada
    /// diretório.
    pub entries: Vec<Entry>,
    /// A listagem parou em um dos limites.
    pub truncated: bool,
    /// Diretórios que não puderam ser lidos (por exemplo, sem permissão).
    pub unreadable: Vec<PathBuf>,
}

/// Lista a árvore sob `root` em largura. Links simbólicos aparecem com o tipo
/// do alvo, mas diretórios alcançados por link não são percorridos, o que
/// evita ciclos e saídas do projeto. Arquivos ocultos são incluídos: o
/// explorador decide se os mostra.
pub fn list(root: &Path, limits: ListLimits) -> Listing {
    list_with(root, limits, |_| false)
}

/// Pastas que a busca de arquivos da paleta não percorre: saídas de build,
/// dependências e pastas ocultas.
pub const SEARCH_SKIPPED: [&str; 2] = ["target", "node_modules"];

/// Arquivos do workspace para a busca da paleta, relativos à raiz, sem as
/// pastas de [`SEARCH_SKIPPED`] nem pastas ocultas.
pub fn search_files(root: &Path, limits: ListLimits) -> Vec<PathBuf> {
    list_with(root, limits, |name| {
        name.to_str()
            .is_some_and(|name| name.starts_with('.') || SEARCH_SKIPPED.contains(&name))
    })
    .entries
    .into_iter()
    .filter(|entry| entry.kind == EntryKind::File)
    .map(|entry| entry.path)
    .collect()
}

/// Como [`list`], sem descer nas pastas para as quais `skip_dir` responde sim.
fn list_with(
    root: &Path,
    limits: ListLimits,
    skip_dir: impl Fn(&std::ffi::OsStr) -> bool,
) -> Listing {
    let mut listing = Listing {
        entries: Vec::new(),
        truncated: false,
        unreadable: Vec::new(),
    };
    let mut queue = VecDeque::from([(PathBuf::new(), 0usize)]);
    while let Some((relative, depth)) = queue.pop_front() {
        let Ok(reader) = fs::read_dir(root.join(&relative)) else {
            listing.unreadable.push(relative);
            continue;
        };
        let mut children: Vec<_> = reader.filter_map(Result::ok).collect();
        children.sort_by_key(|child| child.file_name());
        for child in children {
            let name = child.file_name();
            if SKIPPED.iter().any(|skip| name == *skip) {
                continue;
            }
            if listing.entries.len() >= limits.max_entries {
                listing.truncated = true;
                return listing;
            }
            let Ok(file_type) = child.file_type() else {
                continue;
            };
            let path = relative.join(&name);
            let directory = if file_type.is_symlink() {
                fs::metadata(child.path()).is_ok_and(|m| m.is_dir())
            } else {
                file_type.is_dir()
            };
            if directory && skip_dir(&name) {
                continue;
            }
            if directory && !file_type.is_symlink() {
                if depth + 1 < limits.max_depth {
                    queue.push_back((path.clone(), depth + 1));
                } else {
                    listing.truncated = true;
                }
            }
            listing.entries.push(Entry {
                path,
                kind: if directory {
                    EntryKind::Directory
                } else {
                    EntryKind::File
                },
            });
        }
    }
    listing
}

/// Lista só os filhos diretos de `relative` (relativo à raiz), em ordem de
/// nome, com as mesmas regras de [`list`]. Serve ao explorador, que lista uma
/// pasta quando ela é expandida.
pub fn list_children(root: &Path, relative: &Path) -> io::Result<Vec<Entry>> {
    let mut children: Vec<_> = fs::read_dir(root.join(relative))?
        .filter_map(Result::ok)
        .collect();
    children.sort_by_key(|child| child.file_name());
    Ok(children
        .into_iter()
        .filter(|child| !SKIPPED.iter().any(|skip| child.file_name() == *skip))
        .filter_map(|child| {
            let file_type = child.file_type().ok()?;
            let directory = if file_type.is_symlink() {
                fs::metadata(child.path()).is_ok_and(|m| m.is_dir())
            } else {
                file_type.is_dir()
            };
            Some(Entry {
                path: relative.join(child.file_name()),
                kind: if directory {
                    EntryKind::Directory
                } else {
                    EntryKind::File
                },
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_root_by_marker() {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("src/app")).unwrap();
        fs::write(root.join("src/app/mod.rs"), "").unwrap();
        assert_eq!(find_root(&root.join("src/app/mod.rs")), Some(root.clone()));
        assert_eq!(find_root(&root.join("src")), Some(root.clone()));
        assert_eq!(find_root(&root.join("src/novo.rs")), Some(root.clone()));

        let loose = tempfile::tempdir().unwrap();
        let file = loose.path().join("nota.txt");
        fs::write(&file, "").unwrap();
        // Sem marcador em nenhum ancestral (tempdir costuma estar em /tmp).
        if !loose
            .path()
            .ancestors()
            .any(|d| ROOT_MARKERS.iter().any(|m| d.join(m).exists()))
        {
            assert_eq!(find_root(&file), None);
            assert_eq!(find_root(loose.path()), Some(loose.path().to_path_buf()));
        }
    }

    #[test]
    fn lists_breadth_first_and_respects_limits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join(".git/objects")).unwrap();
        fs::create_dir_all(root.join("src/app")).unwrap();
        fs::write(root.join("src/app/mod.rs"), "").unwrap();
        fs::write(root.join("README.md"), "").unwrap();
        fs::write(root.join(".env"), "").unwrap();

        let listing = list(root, ListLimits::default());
        let paths: Vec<_> = listing.entries.iter().map(|e| e.path.clone()).collect();
        let expected: Vec<PathBuf> = [".env", "README.md", "src", "src/app", "src/app/mod.rs"]
            .iter()
            .map(PathBuf::from)
            .collect();
        assert_eq!(paths, expected);
        assert!(!listing.truncated);

        let short = list(
            root,
            ListLimits {
                max_entries: 2,
                max_depth: 32,
            },
        );
        assert_eq!(short.entries.len(), 2);
        assert!(short.truncated);
    }

    #[test]
    fn search_skips_build_and_hidden_folders() {
        let dir = tempfile::tempdir().unwrap();
        for folder in ["src", "target/debug", "node_modules/x", ".cache"] {
            fs::create_dir_all(dir.path().join(folder)).unwrap();
        }
        for file in [
            "src/a.rs",
            "target/debug/b",
            "node_modules/x/c.js",
            ".cache/d",
            ".env",
        ] {
            fs::write(dir.path().join(file), "").unwrap();
        }
        let files = search_files(dir.path(), ListLimits::default());
        assert_eq!(files, [PathBuf::from(".env"), PathBuf::from("src/a.rs")]);
    }

    #[test]
    fn lists_one_level() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("src/app")).unwrap();
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join("b.txt"), "").unwrap();
        let top = list_children(dir.path(), Path::new("")).unwrap();
        assert_eq!(
            top.iter().map(|e| e.path.clone()).collect::<Vec<_>>(),
            [PathBuf::from("b.txt"), PathBuf::from("src")]
        );
        let src = list_children(dir.path(), Path::new("src")).unwrap();
        assert_eq!(src[0].path, Path::new("src/app"));
        assert_eq!(src[0].kind, EntryKind::Directory);
    }

    #[cfg(unix)]
    #[test]
    fn keeps_the_symlinked_prefix() {
        let dir = tempfile::tempdir().unwrap();
        let real = dir.path().join("real");
        fs::create_dir_all(real.join(".git")).unwrap();
        let link = dir.path().join("atalho");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(find_root(&link.join("a.txt")), Some(link.clone()));
        let root = workspace_root(&link).unwrap();
        assert_eq!(root.path, link);
        assert_eq!(root.resolved, fs::canonicalize(&real).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_directory_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("real")).unwrap();
        fs::write(root.join("real/a.txt"), "").unwrap();
        std::os::unix::fs::symlink(root, root.join("real/loop")).unwrap();
        let listing = list(root, ListLimits::default());
        let link = listing
            .entries
            .iter()
            .find(|e| e.path == Path::new("real/loop"))
            .unwrap();
        assert_eq!(link.kind, EntryKind::Directory);
        assert_eq!(listing.entries.len(), 3);
    }
}
