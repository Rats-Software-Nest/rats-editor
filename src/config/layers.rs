//! Camadas de configuração e resolução em memória (F.1, F.2, F.11).
//!
//! Ler e gravar arquivos é papel do `rats-config`. Aqui ficam as políticas do
//! editor: a ordem das camadas, o que cada camada pode alterar e o que fazer
//! com valores inválidos.

use super::registry::{Scope, Value};
use super::settings::{ProfileSettings, Settings};
use crate::{cli::LaunchOptions, error::SettingError};
use std::collections::HashMap;

/// Origem de um valor, da menor para a maior precedência.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Source {
    /// Valor padrão do editor.
    Default,
    /// Configuração do usuário (`~/.config/rats/rats-editor`).
    User,
    /// Configuração do workspace aberto. Não altera chaves de [`Scope::User`].
    Workspace,
    /// Seleção explícita no lançamento (CLI).
    Launch,
}

/// Conjunto de valores de uma origem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub source: Source,
    entries: Vec<(String, Value)>,
}

impl Layer {
    pub fn new(source: Source) -> Self {
        Self {
            source,
            entries: Vec::new(),
        }
    }

    /// Acrescenta um valor. Uma chave repetida vale pela última ocorrência.
    pub fn with(mut self, key: impl Into<String>, value: Value) -> Self {
        self.entries.push((key.into(), value));
        self
    }

    /// Camada com as seleções explícitas do CLI: modo, frontend e perfil.
    pub fn from_launch(options: &LaunchOptions) -> Self {
        let mut layer = Self::new(Source::Launch);
        let mut add = |key: &str, id: Option<&str>| {
            if let Some(id) = id {
                layer
                    .entries
                    .push((key.to_owned(), Value::Text(id.to_owned())));
            }
        };
        add("startup.mode", options.mode.map(|mode| mode.info().id));
        add("startup.frontend", options.presentation.map(|p| p.id()));
        add("profile.keymap", options.keymap.map(|keymap| keymap.id()));
        layer
    }

    pub fn entries(&self) -> &[(String, Value)] {
        &self.entries
    }
}

/// Problema encontrado ao resolver as camadas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub source: Source,
    pub key: String,
    pub error: SettingError,
}

/// Resultado de [`resolve`]: configuração utilizável, origem de cada valor e
/// problemas ignorados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolution {
    pub settings: Settings,
    pub issues: Vec<Issue>,
    origins: HashMap<String, Source>,
}

impl Resolution {
    /// Camada que definiu o valor efetivo de uma chave.
    pub fn origin(&self, key: &str) -> Source {
        self.origins.get(key).copied().unwrap_or(Source::Default)
    }
}

/// Aplica as camadas sobre os padrões, em ordem de precedência.
///
/// Nenhum valor inválido impede a inicialização: ele é registrado em
/// `issues` e a chave mantém o valor da camada anterior. Um workspace que tenta
/// alterar segurança ou logging é ignorado da mesma forma. Por fim, um perfil
/// `custom` sem nome volta ao perfil padrão.
pub fn resolve(layers: impl IntoIterator<Item = Layer>) -> Resolution {
    let mut layers: Vec<_> = layers.into_iter().collect();
    layers.sort_by_key(|layer| layer.source);

    let mut settings = Settings::default();
    let mut issues = Vec::new();
    let mut origins = HashMap::new();
    let mut report = |source, key: &str, error| {
        issues.push(Issue {
            source,
            key: key.to_owned(),
            error,
        });
    };

    for layer in layers {
        for (key, value) in layer.entries {
            let Some(spec) = Settings::spec(&key) else {
                report(layer.source, &key, SettingError::UnknownKey);
                continue;
            };
            if spec.scope == Scope::User && layer.source == Source::Workspace {
                report(layer.source, &key, SettingError::UserOnly);
                continue;
            }
            match settings.set(&key, value) {
                Ok(()) => {
                    origins.insert(key, layer.source);
                }
                Err(error) => report(layer.source, &key, error),
            }
        }
    }

    if let Some((key, error)) = settings.custom_profile_issue() {
        let source = origins.remove("profile.keymap").unwrap_or(Source::Default);
        report(source, &key, error);
        settings.profile.keymap = ProfileSettings::default().keymap;
    }

    Resolution {
        settings,
        issues,
        origins,
    }
}
