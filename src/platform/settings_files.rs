//! Configuração em arquivo (I.07).
//!
//! A camada do usuário junta o arquivo comum do ecossistema e o do editor, nos
//! diretórios resolvidos pelo `rats-config`. A camada do workspace vem de `.rats/editor.toml` na raiz do
//! projeto. Os dois viram [`Layer`]s com chaves pontuadas e passam pela mesma
//! resolução e validação de [`rte_core::config::resolve`]: um valor inválido é
//! ignorado e registrado, e um arquivo ilegível não impede o editor de abrir.
//!
//! A seção `[lsp]` não passa pelo registro de chaves: nomes de servidores e
//! opções são livres, e ela vira [`crate::lsp::config::LspConfig`].

use super::dirs::Directories;
use crate::lsp::{
    config::{ConfigIssue, LspConfig},
    servers::ServerTable,
};
use rte_core::{
    cli::LaunchOptions,
    config::{Layer, Resolution, Source, Value, resolve},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
};
use toml::Table;

/// Caminho da configuração do workspace, relativo à raiz.
pub const WORKSPACE_FILE: &str = ".rats/editor.toml";

/// Problema num arquivo de configuração que não chega à resolução.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileIssue {
    /// O arquivo não pôde ser lido ou não é TOML válido; foi ignorado inteiro.
    Unreadable { source: Source, path: PathBuf },
    /// O valor tem um tipo que nenhuma chave aceita (número decimal, data,
    /// lista mista).
    UnsupportedValue { source: Source, key: String },
    /// Valor da seção `[lsp]` ignorado, com o motivo.
    Lsp {
        source: Source,
        key: String,
        reason: &'static str,
    },
}

/// Configuração resolvida e tudo o que foi ignorado no caminho.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedSettings {
    pub resolution: Resolution,
    pub file_issues: Vec<FileIssue>,
    /// Servidores de linguagem, com a seção `[lsp]` aplicada.
    pub lsp_servers: ServerTable,
}

/// Lê usuário e workspace, acrescenta as escolhas do CLI e resolve.
pub fn load_settings(
    dirs: &Directories,
    workspace_root: Option<&Path>,
    options: &LaunchOptions,
) -> LoadedSettings {
    let mut issues = Vec::new();
    let mut lsp = LspConfig::default();
    let mut lsp_issues = Vec::new();
    let mut layers = vec![Layer::from_launch(options)];

    // O arquivo comum vem antes do do editor na mesma camada: a última
    // ocorrência de uma chave vale. Cada um é lido e relatado à parte, para um
    // arquivo quebrado não descartar o outro.
    let mut user = Layer::new(Source::User);
    for path in dirs.global_config.iter().chain([&dirs.user_config]) {
        match read_table(path) {
            Ok(table) => {
                if let Some(section) = table.get("lsp") {
                    lsp.read(Source::User, section, &mut lsp_issues);
                }
                for (key, value) in layer(Source::User, &table, &mut issues).entries() {
                    user = user.with(key.clone(), value.clone());
                }
            }
            Err(_) => issues.push(FileIssue::Unreadable {
                source: Source::User,
                path: path.clone(),
            }),
        }
    }
    layers.push(user);

    if let Some(root) = workspace_root {
        let path = root.join(WORKSPACE_FILE);
        match read_table(&path) {
            Ok(table) => {
                if let Some(section) = table.get("lsp") {
                    lsp.read(Source::Workspace, section, &mut lsp_issues);
                }
                layers.push(layer(Source::Workspace, &table, &mut issues));
            }
            Err(_) => issues.push(FileIssue::Unreadable {
                source: Source::Workspace,
                path,
            }),
        }
    }

    let lsp_servers = lsp.table(&mut lsp_issues);
    issues.extend(lsp_issues.into_iter().map(
        |ConfigIssue {
             source,
             key,
             reason,
         }| FileIssue::Lsp {
            source,
            key,
            reason,
        },
    ));
    LoadedSettings {
        resolution: resolve(layers),
        file_issues: issues,
        lsp_servers,
    }
}

/// Lê um arquivo TOML. Um arquivo ausente vale como tabela vazia.
pub fn read_table(path: &Path) -> io::Result<Table> {
    match fs::read_to_string(path) {
        Ok(text) => text.parse::<Table>().map_err(|error| {
            io::Error::new(io::ErrorKind::InvalidData, error.message().to_owned())
        }),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Table::new()),
        Err(error) => Err(error),
    }
}

/// Converte uma tabela em camada, com tabelas aninhadas virando chaves
/// pontuadas (`[text] tab-width = 2` vira `text.tab-width`).
pub fn layer(source: Source, table: &Table, issues: &mut Vec<FileIssue>) -> Layer {
    let mut entries = Vec::new();
    flatten(source, "", table, &mut entries, issues);
    entries
        .into_iter()
        .fold(Layer::new(source), |layer, (key, value)| {
            layer.with(key, value)
        })
}

fn flatten(
    source: Source,
    prefix: &str,
    table: &Table,
    entries: &mut Vec<(String, Value)>,
    issues: &mut Vec<FileIssue>,
) {
    for (name, value) in table {
        // `[lsp]` tem leitura própria.
        if prefix.is_empty() && name == "lsp" {
            continue;
        }
        let key = match prefix {
            "" => name.clone(),
            _ => format!("{prefix}.{name}"),
        };
        match value {
            toml::Value::Table(inner) => flatten(source, &key, inner, entries, issues),
            other => match convert(other) {
                Some(value) => entries.push((key, value)),
                None => issues.push(FileIssue::UnsupportedValue { source, key }),
            },
        }
    }
}

fn convert(value: &toml::Value) -> Option<Value> {
    Some(match value {
        toml::Value::Boolean(value) => Value::Bool(*value),
        toml::Value::Integer(value) => Value::Integer(*value),
        toml::Value::String(value) => Value::Text(value.clone()),
        toml::Value::Array(items) => Value::Integers(
            items
                .iter()
                .map(toml::Value::as_integer)
                .collect::<Option<Vec<_>>>()?,
        ),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rte_core::{
        config::SettingError,
        modes::{Mode, Region},
    };

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn layers_user_workspace_and_launch() {
        let home = tempfile::tempdir().unwrap();
        let dirs = Directories::under(home.path());
        write(
            dirs.global_config.as_ref().unwrap(),
            "[appearance]\ntheme = \"rats-light\"\n",
        );
        write(
            &dirs.user_config,
            "[text]\ntab-width = 2\nrulers = [80, 100]\n[logging]\nlevel = \"debug\"\n[modes.dev]\nside-panel = false\n",
        );
        let project = tempfile::tempdir().unwrap();
        write(
            &project.path().join(WORKSPACE_FILE),
            "[text]\ntab-width = 8\n[logging]\nlevel = \"trace\"\n[saving]\nautosave-delay-ms = 1.5\n",
        );

        let loaded = load_settings(&dirs, Some(project.path()), &LaunchOptions::default());
        let settings = &loaded.resolution.settings;
        assert_eq!(settings.appearance.theme, "rats-light");
        assert_eq!(settings.text.tab_width, 8);
        assert_eq!(settings.text.rulers, vec![80, 100]);
        assert_eq!(
            loaded.resolution.origin("text.tab-width"),
            Source::Workspace
        );
        assert_eq!(loaded.resolution.origin("logging.level"), Source::User);
        assert_eq!(
            settings.get(&rte_core::config::layout_key(
                Mode::Development,
                Region::SidePanel
            )),
            Some(Value::Bool(false))
        );
        assert!(
            loaded
                .resolution
                .issues
                .iter()
                .any(|issue| issue.key == "logging.level" && issue.error == SettingError::UserOnly)
        );
        assert_eq!(
            loaded.file_issues,
            vec![FileIssue::UnsupportedValue {
                source: Source::Workspace,
                key: "saving.autosave-delay-ms".into()
            }]
        );
    }

    #[test]
    fn unreadable_files_are_reported_and_skipped() {
        let home = tempfile::tempdir().unwrap();
        let dirs = Directories::under(home.path());
        write(dirs.global_config.as_ref().unwrap(), "text = [\n");
        write(&dirs.user_config, "[text]\ntab-width = 2\n");
        let loaded = load_settings(&dirs, None, &LaunchOptions::default());
        assert_eq!(loaded.resolution.settings.text.tab_width, 2);
        assert_eq!(
            loaded.file_issues,
            vec![FileIssue::Unreadable {
                source: Source::User,
                path: dirs.global_config.clone().unwrap()
            }]
        );
    }
}
