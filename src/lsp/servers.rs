//! Servidores de linguagem conhecidos (N.1).
//!
//! Por enquanto a tabela é fixa: cada servidor, o programa procurado no
//! `PATH` e as extensões que ele atende, com o `languageId` do protocolo.
//! A configuração por linguagem fica para uma parte seguinte.

use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

/// Um servidor de linguagem.
#[derive(Debug, PartialEq, Eq)]
pub struct ServerSpec {
    /// Nome mostrado ao usuário e chave do servidor.
    pub name: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    /// Extensão (sem ponto, minúscula) e `languageId`.
    pub languages: &'static [(&'static str, &'static str)],
}

pub const SERVERS: &[ServerSpec] = &[
    ServerSpec {
        name: "rust-analyzer",
        program: "rust-analyzer",
        args: &[],
        languages: &[("rs", "rust")],
    },
    ServerSpec {
        name: "pyright",
        program: "pyright-langserver",
        args: &["--stdio"],
        languages: &[("py", "python"), ("pyi", "python")],
    },
    ServerSpec {
        name: "typescript-language-server",
        program: "typescript-language-server",
        args: &["--stdio"],
        languages: &[
            ("ts", "typescript"),
            ("tsx", "typescriptreact"),
            ("js", "javascript"),
            ("jsx", "javascriptreact"),
            ("mjs", "javascript"),
            ("cjs", "javascript"),
        ],
    },
    ServerSpec {
        name: "gopls",
        program: "gopls",
        args: &[],
        languages: &[("go", "go")],
    },
    ServerSpec {
        name: "clangd",
        program: "clangd",
        args: &[],
        languages: &[
            ("c", "c"),
            ("h", "c"),
            ("cc", "cpp"),
            ("cpp", "cpp"),
            ("cxx", "cpp"),
            ("hpp", "cpp"),
        ],
    },
];

/// Servidor e `languageId` de um arquivo, pela extensão.
pub fn for_path(path: &Path) -> Option<(&'static ServerSpec, &'static str)> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    SERVERS.iter().find_map(|spec| {
        spec.languages
            .iter()
            .find(|(candidate, _)| *candidate == extension)
            .map(|(_, language)| (spec, *language))
    })
}

/// Caminho do programa no `PATH`, se ele existir e for executável.
pub fn find_program(program: &str) -> Option<PathBuf> {
    find_in(program, env::var_os("PATH")?.as_os_str())
}

fn find_in(program: &str, path: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program))
        .find(|candidate| {
            candidate
                .metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn picks_the_server_by_extension() {
        let (spec, language) = for_path(Path::new("src/Main.RS")).unwrap();
        assert_eq!((spec.name, language), ("rust-analyzer", "rust"));
        assert_eq!(
            for_path(Path::new("app.tsx")).map(|(s, l)| (s.name, l)),
            Some(("typescript-language-server", "typescriptreact"))
        );
        assert_eq!(for_path(Path::new("notas.md")), None);
        assert_eq!(for_path(Path::new("Makefile")), None);
    }

    #[test]
    fn finds_only_executables_in_absolute_directories() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("servidor");
        fs::write(&program, "").unwrap();
        let path = env::join_paths([Path::new("relativo"), dir.path()]).unwrap();
        assert_eq!(find_in("servidor", &path), None);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_in("servidor", &path), Some(program));
        assert_eq!(find_in("outro", &path), None);
    }
}
