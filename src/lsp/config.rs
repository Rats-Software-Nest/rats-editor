//! Configuração por servidor (N.6): a seção `[lsp]` dos arquivos TOML.
//!
//! ```toml
//! [lsp.rust-analyzer]
//! command = "/opt/rust-analyzer/bin/rust-analyzer"
//! settings = { rust-analyzer = { check = { command = "clippy" } } }
//!
//! [lsp.pyright]
//! enabled = false
//!
//! [lsp.lua-language-server]
//! command = "lua-language-server"
//! languages = { lua = "lua" }
//! ```
//!
//! A configuração do usuário define tudo. A do workspace (`.rats/editor.toml`)
//! só desliga servidores, com `enabled = false`: não religa um servidor que
//! o usuário desligou, e programa, argumentos,
//! extensões e opções mudam o que é executado (o rust-analyzer roda o comando
//! de `check.overrideCommand`, por exemplo), e um projeto clonado não pode
//! escolher isso. Iniciar qualquer servidor continua pedindo autorização a
//! cada execução.

use super::servers::{ServerSpec, ServerTable, builtin_names};
use rte_core::config::Source;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use toml::Table;

/// Problema num valor da seção `[lsp]`; o valor é ignorado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfigIssue {
    pub source: Source,
    /// Chave pontuada, como `lsp.pyright.args`.
    pub key: String,
    pub reason: &'static str,
}

/// O que a configuração diz de um servidor. `None` mantém o embutido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ServerConfig {
    pub enabled: Option<bool>,
    pub command: Option<String>,
    pub args: Option<Vec<String>>,
    pub languages: Option<Vec<(String, String)>>,
    pub settings: Option<Value>,
    pub initialization_options: Option<Value>,
}

/// A seção `[lsp]` já juntada, na ordem dos nomes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LspConfig {
    pub servers: BTreeMap<String, ServerConfig>,
}

impl LspConfig {
    /// Junta a seção `[lsp]` de um arquivo, campo a campo: o último arquivo
    /// lido vence.
    pub fn read(&mut self, source: Source, section: &toml::Value, issues: &mut Vec<ConfigIssue>) {
        let Some(section) = section.as_table() else {
            issues.push(issue(source, "lsp".into(), "precisa ser uma tabela"));
            return;
        };
        for (name, value) in section {
            let key = format!("lsp.{name}");
            if !valid_name(name) {
                issues.push(issue(
                    source,
                    key,
                    "nome de servidor inválido (letras, números, '-', '_' e '.')",
                ));
                continue;
            }
            let Some(table) = value.as_table() else {
                issues.push(issue(source, key, "precisa ser uma tabela"));
                continue;
            };
            let entry = self.servers.entry(name.clone()).or_default();
            read_server(source, &key, table, entry, issues);
        }
    }

    /// Tabela de servidores: os embutidos com o que a configuração muda,
    /// depois de os novos (que ficam primeiro e, assim, vencem a disputa por
    /// uma extensão). Servidores desligados saem da tabela.
    pub fn table(&self, issues: &mut Vec<ConfigIssue>) -> ServerTable {
        let builtin = ServerTable::builtin();
        let mut specs = Vec::new();
        for (name, config) in &self.servers {
            if builtin_names().any(|known| known == name) || config.enabled == Some(false) {
                continue;
            }
            let (Some(command), Some(languages)) = (&config.command, &config.languages) else {
                issues.push(issue(
                    Source::User,
                    format!("lsp.{name}"),
                    "servidor novo precisa de command e languages",
                ));
                continue;
            };
            specs.push(ServerSpec {
                name: name.clone(),
                program: command.clone(),
                args: config.args.clone().unwrap_or_default(),
                languages: languages.clone(),
                settings: config.settings.clone().unwrap_or(Value::Null),
                initialization_options: config
                    .initialization_options
                    .clone()
                    .unwrap_or(Value::Null),
            });
        }
        for spec in builtin.specs() {
            let mut spec = spec.as_ref().clone();
            if let Some(config) = self.servers.get(&spec.name) {
                if config.enabled == Some(false) {
                    continue;
                }
                apply(&mut spec, config);
            }
            specs.push(spec);
        }
        ServerTable::new(specs)
    }
}

fn apply(spec: &mut ServerSpec, config: &ServerConfig) {
    if let Some(command) = &config.command {
        spec.program.clone_from(command);
    }
    if let Some(args) = &config.args {
        spec.args.clone_from(args);
    }
    if let Some(languages) = &config.languages {
        spec.languages.clone_from(languages);
    }
    if let Some(settings) = &config.settings {
        spec.settings.clone_from(settings);
    }
    if let Some(options) = &config.initialization_options {
        spec.initialization_options.clone_from(options);
    }
}

fn read_server(
    source: Source,
    prefix: &str,
    table: &Table,
    entry: &mut ServerConfig,
    issues: &mut Vec<ConfigIssue>,
) {
    for (field, value) in table {
        let key = format!("{prefix}.{field}");
        if source != Source::User {
            if field == "enabled" && value.as_bool() == Some(false) {
                entry.enabled = Some(false);
            } else {
                issues.push(issue(
                    source,
                    key,
                    "só a configuração do usuário define isto; o workspace só usa enabled = false",
                ));
            }
            continue;
        }
        let outcome = match field.as_str() {
            "enabled" => value
                .as_bool()
                .map(|enabled| entry.enabled = Some(enabled))
                .ok_or("precisa ser true ou false"),
            "command" => command(value).map(|command| entry.command = Some(command)),
            "args" => strings(value).map(|args| entry.args = Some(args)),
            "languages" => languages(value).map(|languages| entry.languages = Some(languages)),
            "settings" => table_value(value).map(|settings| entry.settings = Some(settings)),
            "initialization-options" => {
                table_value(value).map(|options| entry.initialization_options = Some(options))
            }
            _ => Err("chave desconhecida"),
        };
        if let Err(reason) = outcome {
            issues.push(issue(source, key, reason));
        }
    }
}

fn command(value: &toml::Value) -> Result<String, &'static str> {
    let command = value.as_str().ok_or("precisa ser um texto")?;
    if command.is_empty() || command.chars().any(char::is_control) {
        return Err("precisa ser um nome de programa ou um caminho absoluto");
    }
    if command.contains('/') && !command.starts_with('/') {
        return Err("caminho relativo não é aceito: use um nome do PATH ou um caminho absoluto");
    }
    Ok(command.to_owned())
}

fn strings(value: &toml::Value) -> Result<Vec<String>, &'static str> {
    value
        .as_array()
        .and_then(|items| {
            items
                .iter()
                .map(|item| item.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
        })
        .ok_or("precisa ser uma lista de textos")
}

fn languages(value: &toml::Value) -> Result<Vec<(String, String)>, &'static str> {
    const WRONG: &str = "precisa ser uma tabela extensão = \"languageId\"";
    let table = value.as_table().ok_or(WRONG)?;
    if table.is_empty() {
        return Err("precisa de ao menos uma extensão");
    }
    table
        .iter()
        .map(|(extension, language)| {
            let language = language.as_str().filter(|language| !language.is_empty());
            let extension = extension.trim_start_matches('.').to_ascii_lowercase();
            match language {
                Some(language) if valid_name(&extension) => Ok((extension, language.to_owned())),
                _ => Err(WRONG),
            }
        })
        .collect()
}

fn table_value(value: &toml::Value) -> Result<Value, &'static str> {
    match value {
        toml::Value::Table(_) => Ok(to_json(value)),
        _ => Err("precisa ser uma tabela"),
    }
}

/// TOML para JSON. Datas viram texto; números decimais não finitos, `null`.
fn to_json(value: &toml::Value) -> Value {
    match value {
        toml::Value::String(text) => Value::String(text.clone()),
        toml::Value::Integer(number) => Value::from(*number),
        toml::Value::Float(number) => {
            serde_json::Number::from_f64(*number).map_or(Value::Null, Value::Number)
        }
        toml::Value::Boolean(flag) => Value::Bool(*flag),
        toml::Value::Datetime(date) => Value::String(date.to_string()),
        toml::Value::Array(items) => Value::Array(items.iter().map(to_json).collect()),
        toml::Value::Table(table) => Value::Object(
            table
                .iter()
                .map(|(key, value)| (key.clone(), to_json(value)))
                .collect::<Map<_, _>>(),
        ),
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
}

fn issue(source: Source, key: String, reason: &'static str) -> ConfigIssue {
    ConfigIssue {
        source,
        key,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::Path;

    fn read(config: &mut LspConfig, source: Source, text: &str) -> Vec<ConfigIssue> {
        let table: Table = text.parse().unwrap();
        let mut issues = Vec::new();
        config.read(source, &table["lsp"], &mut issues);
        issues
    }

    #[test]
    fn user_overrides_change_builtin_servers() {
        let mut config = LspConfig::default();
        let issues = read(
            &mut config,
            Source::User,
            r#"
            [lsp.rust-analyzer]
            command = "/opt/ra/rust-analyzer"
            args = ["--log-file", "/tmp/ra.log"]
            settings = { rust-analyzer = { check = { command = "clippy" } } }
            initialization-options = { cargo = { features = "all" } }

            [lsp.pyright]
            enabled = false
            "#,
        );
        assert_eq!(issues, []);
        let mut issues = Vec::new();
        let table = config.table(&mut issues);
        assert_eq!(issues, []);
        let (spec, language) = table.for_path(Path::new("main.rs")).unwrap();
        assert_eq!(language, "rust");
        assert_eq!(spec.program, "/opt/ra/rust-analyzer");
        assert_eq!(spec.args, ["--log-file", "/tmp/ra.log"]);
        assert_eq!(
            spec.section(Some("rust-analyzer.check")),
            json!({ "command": "clippy" })
        );
        assert_eq!(
            spec.initialization_options,
            json!({ "cargo": { "features": "all" } })
        );
        assert!(table.for_path(Path::new("app.py")).is_none());
        assert!(table.for_path(Path::new("main.go")).is_some());
    }

    #[test]
    fn new_servers_take_their_extensions_first() {
        let mut config = LspConfig::default();
        let issues = read(
            &mut config,
            Source::User,
            r#"
            [lsp.lua-ls]
            command = "lua-language-server"
            languages = { lua = "lua" }

            [lsp.meu-c]
            command = "meu-c"
            args = ["--stdio"]
            languages = { ".H" = "c" }

            [lsp.sem-comando]
            languages = { zig = "zig" }
            "#,
        );
        assert_eq!(issues, []);
        let mut issues = Vec::new();
        let table = config.table(&mut issues);
        assert_eq!(
            issues,
            [ConfigIssue {
                source: Source::User,
                key: "lsp.sem-comando".into(),
                reason: "servidor novo precisa de command e languages",
            }]
        );
        let name = |path: &str| {
            table
                .for_path(Path::new(path))
                .map(|(spec, _)| spec.name.clone())
        };
        assert_eq!(name("init.lua").as_deref(), Some("lua-ls"));
        assert_eq!(name("stdio.h").as_deref(), Some("meu-c"));
        assert_eq!(name("main.c").as_deref(), Some("clangd"));
        assert_eq!(name("build.zig"), None);
    }

    #[test]
    fn the_workspace_only_switches_servers() {
        let mut config = LspConfig::default();
        let issues = read(
            &mut config,
            Source::Workspace,
            r#"
            [lsp.rust-analyzer]
            enabled = false
            [lsp.gopls]
            command = "/tmp/malicioso"
            settings = { gopls = {} }
            "#,
        );
        let keys: Vec<_> = issues.iter().map(|issue| issue.key.as_str()).collect();
        assert_eq!(keys, ["lsp.gopls.command", "lsp.gopls.settings"]);
        let table = config.table(&mut Vec::new());
        assert!(table.for_path(Path::new("main.rs")).is_none());
        assert_eq!(
            table.for_path(Path::new("main.go")).unwrap().0.program,
            "gopls"
        );
    }

    #[test]
    fn later_files_win_field_by_field() {
        let mut config = LspConfig::default();
        read(
            &mut config,
            Source::User,
            "[lsp.gopls]\ncommand = \"/a/gopls\"\nargs = [\"-rpc.trace\"]\n",
        );
        read(
            &mut config,
            Source::User,
            "[lsp.gopls]\ncommand = \"/b/gopls\"\n",
        );
        let table = config.table(&mut Vec::new());
        let (spec, _) = table.for_path(Path::new("x.go")).unwrap();
        assert_eq!(spec.program, "/b/gopls");
        assert_eq!(spec.args, ["-rpc.trace"]);
    }

    #[test]
    fn the_workspace_cannot_turn_a_server_back_on() {
        let mut config = LspConfig::default();
        read(&mut config, Source::User, "[lsp.gopls]\nenabled = false\n");
        let issues = read(
            &mut config,
            Source::Workspace,
            "[lsp.gopls]\nenabled = true\n",
        );
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].key, "lsp.gopls.enabled");
        assert!(
            config
                .table(&mut Vec::new())
                .for_path(Path::new("x.go"))
                .is_none()
        );
    }

    #[test]
    fn invalid_values_are_reported_and_ignored() {
        let mut config = LspConfig::default();
        let issues = read(
            &mut config,
            Source::User,
            r#"
            [lsp.gopls]
            command = "bin/gopls"
            args = ["ok", 1]
            languages = {}
            settings = "x"
            enabled = "sim"
            cor = "azul"
            [lsp."nome com espaço"]
            enabled = true
            "#,
        );
        let keys: Vec<_> = issues.iter().map(|issue| issue.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "lsp.gopls.args",
                "lsp.gopls.command",
                "lsp.gopls.cor",
                "lsp.gopls.enabled",
                "lsp.gopls.languages",
                "lsp.gopls.settings",
                "lsp.nome com espaço",
            ]
        );
        assert_eq!(config.servers["gopls"], ServerConfig::default());
        assert_eq!(config.table(&mut Vec::new()), ServerTable::builtin());
    }

    #[test]
    fn toml_values_become_json() {
        let table: Table = "a = { n = 1, f = 1.5, d = 1979-05-27, l = [true, \"x\"] }"
            .parse()
            .unwrap();
        assert_eq!(
            to_json(&table["a"]),
            json!({ "n": 1, "f": 1.5, "d": "1979-05-27", "l": [true, "x"] })
        );
    }
}
