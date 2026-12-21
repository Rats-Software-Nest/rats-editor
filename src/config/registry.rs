//! Chaves de configuração: leitura, escrita validada e descrição (F.1, F.11).

use super::Preferences;
use super::settings::{
    Animations, Autosave, Density, ExternalChangePolicy, Indentation, LineEnding, LineNumbers,
    LogLevel, Permission, Settings,
};
use crate::{
    error::SettingError,
    frontend::Presentation,
    keymap::Keymap,
    modes::{Flag, LayoutOverride, Mode, Region},
};
use std::path::PathBuf;

/// Valor de configuração, independente do formato de arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Bool(bool),
    Integer(i64),
    Text(String),
    /// Caminho que pode não ser UTF-8.
    Path(PathBuf),
    Integers(Vec<i64>),
}

/// Tipo esperado por uma chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueKind {
    Bool,
    Integer {
        min: i64,
        max: i64,
    },
    /// Um dos identificadores de [`SettingSpec::choices`].
    Choice,
    Text,
    /// Caminho absoluto; texto vazio desfaz a escolha.
    Path,
    Integers {
        min: i64,
        max: i64,
        max_len: usize,
    },
}

/// Quem pode alterar uma chave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Usuário e workspace.
    Any,
    /// Só a configuração do usuário: um workspace não confiável não pode
    /// mudar segurança nem logging.
    User,
}

/// Descrição de uma chave para validação, paleta e documentação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingSpec {
    pub key: String,
    pub kind: ValueKind,
    pub scope: Scope,
    pub summary: &'static str,
    /// Identificadores aceitos por uma chave [`ValueKind::Choice`].
    pub choices: Vec<&'static str>,
}

struct Entry {
    key: &'static str,
    kind: ValueKind,
    scope: Scope,
    summary: &'static str,
    choices: fn() -> Vec<&'static str>,
}

const fn none() -> fn() -> Vec<&'static str> {
    Vec::new
}

macro_rules! entry {
    ($key:literal, $kind:expr, $scope:ident, $summary:literal) => {
        Entry {
            key: $key,
            kind: $kind,
            scope: Scope::$scope,
            summary: $summary,
            choices: none(),
        }
    };
    ($key:literal, choice $choices:expr, $scope:ident, $summary:literal) => {
        Entry {
            key: $key,
            kind: ValueKind::Choice,
            scope: Scope::$scope,
            summary: $summary,
            choices: || $choices.iter().map(|value| value.id()).collect(),
        }
    };
}

const fn int(min: i64, max: i64) -> ValueKind {
    ValueKind::Integer { min, max }
}

const B: ValueKind = ValueKind::Bool;

/// Chaves fixas. As chaves `modes.<modo>.<região>` são geradas em [`Settings::specs`].
static ENTRIES: &[Entry] = &[
    Entry {
        key: "startup.mode",
        kind: ValueKind::Choice,
        scope: Scope::Any,
        summary: "Modo de interface inicial",
        choices: || Mode::ALL.iter().map(|mode| mode.info().id).collect(),
    },
    entry!("startup.frontend", choice Presentation::ALL, Any, "Frontend inicial"),
    entry!("startup.restore-session", B, Any, "Reabrir a última sessão"),
    entry!(
        "startup.welcome-screen",
        B,
        Any,
        "Tela inicial quando nada é aberto"
    ),
    entry!(
        "modes.remember-layout",
        B,
        Any,
        "Guardar na sessão os ajustes de regiões"
    ),
    entry!(
        "frontend.tui.rounded-borders",
        B,
        Any,
        "Bordas arredondadas na TUI"
    ),
    entry!("frontend.tui.mouse", B, Any, "Captura de mouse na TUI"),
    entry!(
        "frontend.gui.corner-radius",
        int(0, 16),
        Any,
        "Raio dos cantos na GUI"
    ),
    entry!("profile.keymap", choice Keymap::ALL, Any, "Perfil de edição"),
    entry!(
        "profile.custom-name",
        ValueKind::Text,
        Any,
        "Nome do perfil personalizado"
    ),
    entry!("profile.leader", ValueKind::Text, Any, "Tecla líder"),
    entry!("appearance.theme", ValueKind::Text, Any, "Tema"),
    entry!(
        "appearance.font-family",
        ValueKind::Text,
        Any,
        "Família da fonte"
    ),
    entry!(
        "appearance.font-size",
        int(6, 72),
        Any,
        "Tamanho da fonte em pontos"
    ),
    entry!(
        "appearance.line-height",
        int(100, 300),
        Any,
        "Altura de linha em %"
    ),
    entry!("appearance.ligatures", B, Any, "Ligaduras"),
    entry!("appearance.density", choice Density::ALL, Any, "Densidade"),
    entry!("appearance.animations", choice Animations::ALL, Any, "Animações"),
    entry!("appearance.high-contrast", B, Any, "Alto contraste"),
    entry!(
        "appearance.ui-scale",
        int(50, 300),
        Any,
        "Escala da interface em %"
    ),
    entry!("text.tab-width", int(1, 16), Any, "Largura da tabulação"),
    entry!("text.indentation", choice Indentation::ALL, Any, "Indentação"),
    entry!("text.line-numbers", choice LineNumbers::ALL, Any, "Estilo da numeração"),
    entry!("text.word-wrap", B, Any, "Quebra de linha visual"),
    entry!("text.auto-indent", B, Any, "Indentação automática"),
    entry!(
        "text.auto-close-pairs",
        B,
        Any,
        "Fechar pares automaticamente"
    ),
    entry!(
        "text.trim-trailing-whitespace",
        B,
        Any,
        "Remover espaços no fim da linha ao salvar"
    ),
    entry!(
        "text.insert-final-newline",
        B,
        Any,
        "Garantir quebra de linha final ao salvar"
    ),
    entry!("text.line-ending", choice LineEnding::ALL, Any, "Fim de linha de documentos novos"),
    entry!(
        "text.rulers",
        ValueKind::Integers {
            min: 1,
            max: 400,
            max_len: 8
        },
        Any,
        "Colunas das réguas"
    ),
    entry!("saving.autosave", choice Autosave::ALL, Any, "Salvamento automático"),
    entry!(
        "saving.autosave-delay-ms",
        int(250, 600_000),
        Any,
        "Espera do salvamento automático"
    ),
    entry!(
        "saving.external-change",
        choice ExternalChangePolicy::ALL,
        Any,
        "Reação a mudanças externas"
    ),
    entry!("saving.recovery-snapshots", B, Any, "Cópias de recuperação"),
    entry!("saving.format-on-save", B, Any, "Formatar ao salvar"),
    entry!("security.external-processes", choice Permission::ALL, User, "Processos externos"),
    entry!(
        "security.follow-external-symlinks",
        B,
        User,
        "Seguir links para fora do workspace"
    ),
    entry!(
        "security.large-file-limit-mib",
        int(1, 4096),
        User,
        "Limite de arquivo grande"
    ),
    entry!("logging.level", choice LogLevel::ALL, User, "Nível dos logs"),
    entry!(
        "logging.directory",
        ValueKind::Path,
        User,
        "Diretório dos logs"
    ),
    entry!(
        "logging.retention-days",
        int(1, 365),
        User,
        "Retenção dos logs em dias"
    ),
    entry!(
        "logging.max-file-mib",
        int(1, 1024),
        User,
        "Tamanho máximo de cada log"
    ),
    entry!(
        "logging.record-paths",
        B,
        User,
        "Registrar caminhos nos logs"
    ),
];

impl Settings {
    /// Todas as chaves, inclusive `modes.<modo>.<região>` para cada par.
    pub fn specs() -> Vec<SettingSpec> {
        let fixed = ENTRIES.iter().map(|entry| SettingSpec {
            key: entry.key.to_owned(),
            kind: entry.kind,
            scope: entry.scope,
            summary: entry.summary,
            choices: (entry.choices)(),
        });
        let layout = Mode::ALL.into_iter().flat_map(|mode| {
            Region::ALL.iter().map(move |region| SettingSpec {
                key: layout_key(mode, *region),
                kind: ValueKind::Bool,
                scope: Scope::Any,
                summary: "Região visível no modo",
                choices: Vec::new(),
            })
        });
        fixed.chain(layout).collect()
    }

    /// Descrição de uma chave, ou `None` se ela não existe.
    pub fn spec(key: &str) -> Option<SettingSpec> {
        Self::specs().into_iter().find(|spec| spec.key == key)
    }

    /// Seleção de lançamento derivada da configuração, antes do CLI.
    pub fn preferences(&self) -> Preferences {
        Preferences {
            mode: self.startup.mode,
            presentation: self.startup.frontend,
            keymap: self.profile.keymap,
        }
    }

    /// Lê o valor efetivo de uma chave.
    pub fn get(&self, key: &str) -> Option<Value> {
        use Value::{Bool, Integer, Text};
        if let Some((mode, region)) = parse_layout_key(key) {
            return Some(Bool(self.region_visible(mode, region)));
        }
        let id = |value: &str| Some(Text(value.to_owned()));
        let (s, m, f, p, a, t, v, x, l) = (
            &self.startup,
            &self.modes,
            &self.frontend,
            &self.profile,
            &self.appearance,
            &self.text,
            &self.saving,
            &self.security,
            &self.logging,
        );
        match key {
            "startup.mode" => id(s.mode.info().id),
            "startup.frontend" => id(s.frontend.id()),
            "startup.restore-session" => Some(Bool(s.restore_session)),
            "startup.welcome-screen" => Some(Bool(s.welcome_screen)),
            "modes.remember-layout" => Some(Bool(m.remember_layout)),
            "frontend.tui.rounded-borders" => Some(Bool(f.tui_rounded_borders)),
            "frontend.tui.mouse" => Some(Bool(f.tui_mouse)),
            "frontend.gui.corner-radius" => Some(Integer(f.gui_corner_radius.into())),
            "profile.keymap" => id(p.keymap.id()),
            "profile.custom-name" => id(p.custom_name.as_deref().unwrap_or_default()),
            "profile.leader" => id(&p.leader),
            "appearance.theme" => id(&a.theme),
            "appearance.font-family" => id(&a.font_family),
            "appearance.font-size" => Some(Integer(a.font_size.into())),
            "appearance.line-height" => Some(Integer(a.line_height.into())),
            "appearance.ligatures" => Some(Bool(a.ligatures)),
            "appearance.density" => id(a.density.id()),
            "appearance.animations" => id(a.animations.id()),
            "appearance.high-contrast" => Some(Bool(a.high_contrast)),
            "appearance.ui-scale" => Some(Integer(a.ui_scale.into())),
            "text.tab-width" => Some(Integer(t.tab_width.into())),
            "text.indentation" => id(t.indentation.id()),
            "text.line-numbers" => id(t.line_numbers.id()),
            "text.word-wrap" => Some(Bool(t.word_wrap)),
            "text.auto-indent" => Some(Bool(t.auto_indent)),
            "text.auto-close-pairs" => Some(Bool(t.auto_close_pairs)),
            "text.trim-trailing-whitespace" => Some(Bool(t.trim_trailing_whitespace)),
            "text.insert-final-newline" => Some(Bool(t.insert_final_newline)),
            "text.line-ending" => id(t.line_ending.id()),
            "text.rulers" => Some(Value::Integers(
                t.rulers.iter().map(|&column| column.into()).collect(),
            )),
            "saving.autosave" => id(v.autosave.id()),
            "saving.autosave-delay-ms" => Some(Integer(v.autosave_delay_ms.into())),
            "saving.external-change" => id(v.external_change.id()),
            "saving.recovery-snapshots" => Some(Bool(v.recovery_snapshots)),
            "saving.format-on-save" => Some(Bool(v.format_on_save)),
            "security.external-processes" => id(x.external_processes.id()),
            "security.follow-external-symlinks" => Some(Bool(x.follow_external_symlinks)),
            "security.large-file-limit-mib" => Some(Integer(x.large_file_limit_mib.into())),
            "logging.level" => id(l.level.id()),
            "logging.directory" => Some(match &l.directory {
                Some(path) => Value::Path(path.clone()),
                None => Text(String::new()),
            }),
            "logging.retention-days" => Some(Integer(l.retention_days.into())),
            "logging.max-file-mib" => Some(Integer(l.max_file_mib.into())),
            "logging.record-paths" => Some(Bool(l.record_paths)),
            _ => None,
        }
    }

    /// Altera uma chave depois de validar o valor (F.11). Em caso de erro nada
    /// muda. Regras que envolvem mais de uma chave ficam em
    /// [`Settings::validate`].
    pub fn set(&mut self, key: &str, value: Value) -> Result<(), SettingError> {
        if let Some((mode, region)) = parse_layout_key(key) {
            return self.set_region_visible(mode, region, boolean(&value)?);
        }
        let kind = ENTRIES
            .iter()
            .find(|entry| entry.key == key)
            .ok_or(SettingError::UnknownKey)?
            .kind;
        let int = || integer(&value, kind);
        let (s, m, f, p, a, t, v, x, l) = (
            &mut self.startup,
            &mut self.modes,
            &mut self.frontend,
            &mut self.profile,
            &mut self.appearance,
            &mut self.text,
            &mut self.saving,
            &mut self.security,
            &mut self.logging,
        );
        match key {
            "startup.mode" => s.mode = choice(&value, Mode::from_id)?,
            "startup.frontend" => s.frontend = choice(&value, Presentation::from_id)?,
            "startup.restore-session" => s.restore_session = boolean(&value)?,
            "startup.welcome-screen" => s.welcome_screen = boolean(&value)?,
            "modes.remember-layout" => m.remember_layout = boolean(&value)?,
            "frontend.tui.rounded-borders" => f.tui_rounded_borders = boolean(&value)?,
            "frontend.tui.mouse" => f.tui_mouse = boolean(&value)?,
            "frontend.gui.corner-radius" => f.gui_corner_radius = narrow(int()?),
            "profile.keymap" => p.keymap = choice(&value, Keymap::parse)?,
            "profile.custom-name" => {
                let name = text(&value)?;
                p.custom_name = match name.is_empty() {
                    true => None,
                    false => Some(identifier(name)?.to_owned()),
                };
            }
            "profile.leader" => p.leader = leader(text(&value)?)?.to_owned(),
            "appearance.theme" => a.theme = identifier(text(&value)?)?.to_owned(),
            "appearance.font-family" => a.font_family = font_family(text(&value)?)?.to_owned(),
            "appearance.font-size" => a.font_size = narrow(int()?),
            "appearance.line-height" => a.line_height = narrow(int()?),
            "appearance.ligatures" => a.ligatures = boolean(&value)?,
            "appearance.density" => a.density = choice(&value, Density::from_id)?,
            "appearance.animations" => a.animations = choice(&value, Animations::from_id)?,
            "appearance.high-contrast" => a.high_contrast = boolean(&value)?,
            "appearance.ui-scale" => a.ui_scale = narrow(int()?),
            "text.tab-width" => t.tab_width = narrow(int()?),
            "text.indentation" => t.indentation = choice(&value, Indentation::from_id)?,
            "text.line-numbers" => t.line_numbers = choice(&value, LineNumbers::from_id)?,
            "text.word-wrap" => t.word_wrap = boolean(&value)?,
            "text.auto-indent" => t.auto_indent = boolean(&value)?,
            "text.auto-close-pairs" => t.auto_close_pairs = boolean(&value)?,
            "text.trim-trailing-whitespace" => t.trim_trailing_whitespace = boolean(&value)?,
            "text.insert-final-newline" => t.insert_final_newline = boolean(&value)?,
            "text.line-ending" => t.line_ending = choice(&value, LineEnding::from_id)?,
            "text.rulers" => t.rulers = integers(&value, kind)?,
            "saving.autosave" => v.autosave = choice(&value, Autosave::from_id)?,
            "saving.autosave-delay-ms" => v.autosave_delay_ms = narrow(int()?),
            "saving.external-change" => {
                v.external_change = choice(&value, ExternalChangePolicy::from_id)?;
            }
            "saving.recovery-snapshots" => v.recovery_snapshots = boolean(&value)?,
            "saving.format-on-save" => v.format_on_save = boolean(&value)?,
            "security.external-processes" => {
                x.external_processes = choice(&value, Permission::from_id)?;
            }
            "security.follow-external-symlinks" => x.follow_external_symlinks = boolean(&value)?,
            "security.large-file-limit-mib" => x.large_file_limit_mib = narrow(int()?),
            "logging.level" => l.level = choice(&value, LogLevel::from_id)?,
            "logging.directory" => l.directory = directory(value)?,
            "logging.retention-days" => l.retention_days = narrow(int()?),
            "logging.max-file-mib" => l.max_file_mib = narrow(int()?),
            "logging.record-paths" => l.record_paths = boolean(&value)?,
            _ => unreachable!("chave registrada sem tratamento: {key}"),
        }
        Ok(())
    }

    /// Confere todas as regras, inclusive as que envolvem mais de uma chave.
    /// Devolve as chaves inválidas com o motivo; vazio significa válido.
    pub fn validate(&self) -> Vec<(String, SettingError)> {
        let mut issues: Vec<_> = ENTRIES
            .iter()
            .filter_map(|entry| {
                let value = self.get(entry.key).expect("chave registrada");
                let result = self.clone().set(entry.key, value);
                result.err().map(|error| (entry.key.to_owned(), error))
            })
            .collect();
        for (index, layout) in self.modes.layout.iter().enumerate() {
            let key = layout_key(layout.mode, layout.region);
            if layout.region.is_locked() && !layout.visible {
                issues.push((key, SettingError::RegionLocked(layout.region)));
            } else if self.modes.layout[..index]
                .iter()
                .any(|other| (other.mode, other.region) == (layout.mode, layout.region))
            {
                issues.push((key, SettingError::Duplicate));
            }
        }
        if let Some(issue) = self.custom_profile_issue() {
            issues.push(issue);
        }
        issues
    }

    pub(super) fn custom_profile_issue(&self) -> Option<(String, SettingError)> {
        (self.profile.keymap == Keymap::Custom && self.profile.custom_name.is_none()).then(|| {
            (
                "profile.custom-name".to_owned(),
                SettingError::MissingCustomName,
            )
        })
    }

    fn region_visible(&self, mode: Mode, region: Region) -> bool {
        self.modes
            .layout
            .iter()
            .rev()
            .find(|layout| layout.mode == mode && layout.region == region)
            .map_or_else(
                || mode.default_regions().contains(region),
                |layout| layout.visible,
            )
    }

    fn set_region_visible(
        &mut self,
        mode: Mode,
        region: Region,
        visible: bool,
    ) -> Result<(), SettingError> {
        if region.is_locked() && !visible {
            return Err(SettingError::RegionLocked(region));
        }
        let layout = &mut self.modes.layout;
        layout.retain(|entry| (entry.mode, entry.region) != (mode, region));
        if mode.default_regions().contains(region) != visible {
            layout.push(LayoutOverride {
                mode,
                region,
                visible,
            });
        }
        Ok(())
    }
}

/// Chave de visibilidade de uma região num modo.
pub fn layout_key(mode: Mode, region: Region) -> String {
    format!("modes.{}.{}", mode.info().id, region.id())
}

fn parse_layout_key(key: &str) -> Option<(Mode, Region)> {
    let (mode, region) = key.strip_prefix("modes.")?.split_once('.')?;
    Some((Mode::from_id(mode)?, Region::from_id(region)?))
}

fn boolean(value: &Value) -> Result<bool, SettingError> {
    match value {
        Value::Bool(value) => Ok(*value),
        _ => Err(SettingError::WrongType(ValueKind::Bool)),
    }
}

fn integer(value: &Value, kind: ValueKind) -> Result<i64, SettingError> {
    let ValueKind::Integer { min, max } = kind else {
        unreachable!("chave inteira sem intervalo")
    };
    match value {
        Value::Integer(value) if (min..=max).contains(value) => Ok(*value),
        Value::Integer(_) => Err(SettingError::OutOfRange { min, max }),
        _ => Err(SettingError::WrongType(kind)),
    }
}

/// Converte um inteiro já conferido contra o intervalo da chave.
fn narrow<T: TryFrom<i64>>(value: i64) -> T {
    T::try_from(value)
        .ok()
        .expect("intervalo da chave cabe no tipo do campo")
}

fn integers<T: TryFrom<i64>>(value: &Value, kind: ValueKind) -> Result<Vec<T>, SettingError> {
    let ValueKind::Integers { min, max, max_len } = kind else {
        unreachable!("chave de lista sem limites")
    };
    let Value::Integers(values) = value else {
        return Err(SettingError::WrongType(kind));
    };
    if values.iter().any(|value| !(min..=max).contains(value)) {
        return Err(SettingError::OutOfRange { min, max });
    }
    let mut values = values.clone();
    values.sort_unstable();
    values.dedup();
    if values.len() > max_len {
        return Err(SettingError::TooMany { max: max_len });
    }
    Ok(values.into_iter().map(narrow).collect())
}

fn text(value: &Value) -> Result<&str, SettingError> {
    match value {
        Value::Text(value) => Ok(value),
        _ => Err(SettingError::WrongType(ValueKind::Text)),
    }
}

fn choice<T>(value: &Value, parse: impl Fn(&str) -> Option<T>) -> Result<T, SettingError> {
    match value {
        Value::Text(id) => parse(id).ok_or(SettingError::UnknownChoice),
        _ => Err(SettingError::WrongType(ValueKind::Choice)),
    }
}

/// Identificador: 1 a 64 caracteres ASCII minúsculos, dígitos ou hífen,
/// começando por letra e sem hífen no fim.
fn identifier(value: &str) -> Result<&str, SettingError> {
    let valid = (1..=64).contains(&value.len())
        && value.starts_with(|c: char| c.is_ascii_lowercase())
        && !value.ends_with('-')
        && value
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
    valid
        .then_some(value)
        .ok_or(SettingError::InvalidIdentifier)
}

/// Tecla líder: identificadores unidos por `+`, como `ctrl+space`.
fn leader(value: &str) -> Result<&str, SettingError> {
    value
        .split('+')
        .try_for_each(|part| identifier(part).map(drop))?;
    Ok(value)
}

fn font_family(value: &str) -> Result<&str, SettingError> {
    let valid = !value.trim().is_empty()
        && value.chars().count() <= 128
        && !value.chars().any(char::is_control);
    valid.then_some(value).ok_or(SettingError::InvalidText)
}

fn directory(value: Value) -> Result<Option<PathBuf>, SettingError> {
    let path = match value {
        Value::Text(text) if text.is_empty() => return Ok(None),
        Value::Text(text) => PathBuf::from(text),
        Value::Path(path) => path,
        _ => return Err(SettingError::WrongType(ValueKind::Path)),
    };
    path.is_absolute()
        .then_some(Some(path))
        .ok_or(SettingError::NotAbsolute)
}
