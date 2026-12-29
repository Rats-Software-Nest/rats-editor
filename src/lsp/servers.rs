//! Servidores de linguagem (N.1 e N.6).
//!
//! A tabela embutida diz, para cada servidor, o programa procurado no `PATH`
//! e as extensões que ele atende, com o `languageId` do protocolo. A seção
//! `[lsp]` da configuração do usuário troca programa, argumentos, extensões e
//! opções de um servidor, desliga servidores e acrescenta novos
//! ([`super::config`]).

use serde_json::Value;
use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Um servidor de linguagem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerSpec {
    /// Nome mostrado ao usuário e chave do servidor.
    pub name: String,
    /// Nome procurado no `PATH` ou caminho absoluto.
    pub program: String,
    pub args: Vec<String>,
    /// Extensão (sem ponto, minúscula) e `languageId`.
    pub languages: Vec<(String, String)>,
    /// Respostas a `workspace/configuration` e conteúdo de
    /// `workspace/didChangeConfiguration`; `Null` deixa o padrão do servidor.
    pub settings: Value,
    /// `initializationOptions` do `initialize`; `Null` não manda nada.
    pub initialization_options: Value,
}

impl ServerSpec {
    /// `languageId` de um arquivo, se este servidor atende a extensão dele.
    pub fn language_for(&self, path: &Path) -> Option<&str> {
        let extension = path.extension()?.to_str()?.to_ascii_lowercase();
        self.languages
            .iter()
            .find(|(candidate, _)| *candidate == extension)
            .map(|(_, language)| language.as_str())
    }

    /// Parte de `settings` pedida por `workspace/configuration`: a seção
    /// `a.b` é procurada como tabelas aninhadas e, se não houver, como chave
    /// literal `"a.b"`. Sem seção, tudo.
    pub fn section(&self, section: Option<&str>) -> Value {
        let Some(section) = section.filter(|section| !section.is_empty()) else {
            return self.settings.clone();
        };
        let nested = section
            .split('.')
            .try_fold(&self.settings, |value, part| value.get(part));
        nested
            .or_else(|| self.settings.get(section))
            .cloned()
            .unwrap_or(Value::Null)
    }
}

/// Servidores embutidos: nome, programa, argumentos e extensões.
type Builtin = (
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [(&'static str, &'static str)],
);

const BUILTIN: &[Builtin] = &[
    ("rust-analyzer", "rust-analyzer", &[], &[("rs", "rust")]),
    (
        "pyright",
        "pyright-langserver",
        &["--stdio"],
        &[("py", "python"), ("pyi", "python")],
    ),
    (
        "typescript-language-server",
        "typescript-language-server",
        &["--stdio"],
        &[
            ("ts", "typescript"),
            ("tsx", "typescriptreact"),
            ("js", "javascript"),
            ("jsx", "javascriptreact"),
            ("mjs", "javascript"),
            ("cjs", "javascript"),
        ],
    ),
    ("gopls", "gopls", &[], &[("go", "go")]),
    (
        "clangd",
        "clangd",
        &[],
        &[
            ("c", "c"),
            ("h", "c"),
            ("cc", "cpp"),
            ("cpp", "cpp"),
            ("cxx", "cpp"),
            ("hpp", "cpp"),
        ],
    ),
];

/// Nomes dos servidores embutidos.
pub fn builtin_names() -> impl Iterator<Item = &'static str> {
    BUILTIN.iter().map(|(name, ..)| *name)
}

/// Servidores em uso, na ordem em que disputam uma extensão.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerTable {
    specs: Vec<Arc<ServerSpec>>,
}

impl Default for ServerTable {
    fn default() -> Self {
        Self::builtin()
    }
}

impl ServerTable {
    /// A tabela embutida, sem configuração.
    pub fn builtin() -> Self {
        Self::new(
            BUILTIN
                .iter()
                .map(|(name, program, args, languages)| ServerSpec {
                    name: (*name).to_owned(),
                    program: (*program).to_owned(),
                    args: args.iter().map(|arg| (*arg).to_owned()).collect(),
                    languages: languages
                        .iter()
                        .map(|(extension, language)| {
                            ((*extension).to_owned(), (*language).to_owned())
                        })
                        .collect(),
                    settings: Value::Null,
                    initialization_options: Value::Null,
                })
                .collect(),
        )
    }

    /// Tabela com estes servidores; o primeiro que atende uma extensão fica
    /// com ela.
    pub fn new(specs: Vec<ServerSpec>) -> Self {
        Self {
            specs: specs.into_iter().map(Arc::new).collect(),
        }
    }

    pub fn specs(&self) -> &[Arc<ServerSpec>] {
        &self.specs
    }

    /// Servidor e `languageId` de um arquivo, pela extensão.
    pub fn for_path(&self, path: &Path) -> Option<(Arc<ServerSpec>, String)> {
        self.specs.iter().find_map(|spec| {
            spec.language_for(path)
                .map(|language| (spec.clone(), language.to_owned()))
        })
    }
}

/// Caminho do programa no `PATH`, se ele existir e for executável.
/// Um caminho absoluto vale como está, se for um executável.
pub fn find_program(program: &str) -> Option<PathBuf> {
    let path = Path::new(program);
    if path.is_absolute() {
        return is_executable(path).then(|| path.to_path_buf());
    }
    find_in(program, env::var_os("PATH")?.as_os_str())
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn find_in(program: &str, path: &OsStr) -> Option<PathBuf> {
    env::split_paths(path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(program))
        .find(|candidate| is_executable(candidate))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[test]
    fn picks_the_server_by_extension() {
        let table = ServerTable::builtin();
        let named = |path: &str| {
            table
                .for_path(Path::new(path))
                .map(|(spec, language)| (spec.name.clone(), language))
        };
        assert_eq!(
            named("src/Main.RS"),
            Some(("rust-analyzer".into(), "rust".into()))
        );
        assert_eq!(
            named("app.tsx"),
            Some((
                "typescript-language-server".into(),
                "typescriptreact".into()
            ))
        );
        assert_eq!(named("notas.md"), None);
        assert_eq!(named("Makefile"), None);
    }

    #[test]
    fn sections_follow_nested_tables_then_literal_keys() {
        let mut spec = ServerTable::builtin().specs()[0].as_ref().clone();
        spec.settings = serde_json::json!({
            "rust-analyzer": { "check": { "command": "clippy" } },
            "python.analysis": { "typeCheckingMode": "strict" }
        });
        assert_eq!(
            spec.section(Some("rust-analyzer.check")),
            serde_json::json!({ "command": "clippy" })
        );
        assert_eq!(
            spec.section(Some("python.analysis")),
            serde_json::json!({ "typeCheckingMode": "strict" })
        );
        assert_eq!(spec.section(Some("gopls")), Value::Null);
        assert_eq!(spec.section(None), spec.settings);
    }

    #[test]
    fn finds_only_executables_in_absolute_directories() {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("servidor");
        fs::write(&program, "").unwrap();
        let path = env::join_paths([Path::new("relativo"), dir.path()]).unwrap();
        assert_eq!(find_in("servidor", &path), None);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(find_in("servidor", &path), Some(program.clone()));
        assert_eq!(find_in("outro", &path), None);
        assert_eq!(
            find_program(program.to_str().unwrap()),
            Some(program.clone())
        );
        assert_eq!(find_program("/nao/existe/servidor"), None);
    }
}
