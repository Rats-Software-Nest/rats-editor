//! Testes das configurações em memória (Frente F).

use rats_editor::{
    app::{Application, SessionId},
    cli::LaunchOptions,
    config::{
        Environment, Layer, LogLevel, LoggingPolicy, LoggingSettings, OFFICIAL_THEMES, Preferences,
        Scope, Settings, Source, Value, ValueKind, layout_key, resolve,
    },
    error::{ConfigurationError, SettingError},
    frontend::Presentation,
    keymap::Keymap,
    modes::{Flag, LayoutOverride, Mode, Region},
};
use std::{collections::HashSet, path::PathBuf};

fn text(value: &str) -> Value {
    Value::Text(value.to_owned())
}

fn absolute(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

#[test]
fn defaults_are_valid_and_match_launch_defaults() {
    let settings = Settings::default();
    assert!(settings.validate().is_empty());
    assert_eq!(settings.preferences(), Preferences::default());
    assert_eq!(
        Preferences::default(),
        Preferences {
            mode: Mode::Minimal,
            presentation: Presentation::Tui,
            keymap: Keymap::Classic,
        }
    );
    assert_eq!(settings.appearance.theme, OFFICIAL_THEMES[0]);
    assert_eq!(
        settings.appearance.font_family,
        "Monaspice Xe Nerd Font Mono"
    );
    assert!(!settings.logging.record_paths);
}

#[test]
fn every_key_is_unique_readable_and_round_trips() {
    let specs = Settings::specs();
    let keys: HashSet<_> = specs.iter().map(|spec| spec.key.clone()).collect();
    assert_eq!(keys.len(), specs.len());
    assert!(specs.len() >= Mode::ALL.len() * Region::ALL.len());

    let defaults = Settings::default();
    for spec in &specs {
        let value = defaults
            .get(&spec.key)
            .unwrap_or_else(|| panic!("{}", spec.key));
        let mut copy = defaults.clone();
        copy.set(&spec.key, value).unwrap();
        assert_eq!(copy, defaults, "{}", spec.key);
        assert!(!spec.summary.is_empty());
        assert_eq!(spec.kind == ValueKind::Choice, !spec.choices.is_empty());
    }
}

#[test]
fn choices_list_stable_ids() {
    let spec = Settings::spec("startup.mode").unwrap();
    assert_eq!(spec.choices.len(), 8);
    assert!(spec.choices.contains(&"dev"));
    let keymaps = Settings::spec("profile.keymap").unwrap().choices;
    assert_eq!(keymaps, ["classic", "vim", "helix", "emacs", "custom"]);
    assert_eq!(
        Settings::spec("startup.frontend").unwrap().choices,
        ["tui", "gui"]
    );
    assert!(Settings::spec("nope").is_none());
}

#[test]
fn security_and_logging_are_user_only() {
    for spec in Settings::specs() {
        let sensitive = spec.key.starts_with("security.") || spec.key.starts_with("logging.");
        assert_eq!(spec.scope == Scope::User, sensitive, "{}", spec.key);
    }
}

#[test]
fn set_rejects_bad_values_without_changing_anything() {
    let mut settings = Settings::default();
    let cases = [
        ("nope", Value::Bool(true), SettingError::UnknownKey),
        (
            "text.word-wrap",
            Value::Integer(1),
            SettingError::WrongType(ValueKind::Bool),
        ),
        (
            "text.tab-width",
            Value::Integer(0),
            SettingError::OutOfRange { min: 1, max: 16 },
        ),
        (
            "text.tab-width",
            text("4"),
            SettingError::WrongType(ValueKind::Integer { min: 1, max: 16 }),
        ),
        ("startup.mode", text("zen"), SettingError::UnknownChoice),
        (
            "startup.mode",
            Value::Bool(true),
            SettingError::WrongType(ValueKind::Choice),
        ),
        (
            "appearance.theme",
            text("Dracula"),
            SettingError::InvalidIdentifier,
        ),
        (
            "appearance.theme",
            text("tema-"),
            SettingError::InvalidIdentifier,
        ),
        (
            "appearance.font-family",
            text("  "),
            SettingError::InvalidText,
        ),
        (
            "appearance.font-family",
            text("Mono\n"),
            SettingError::InvalidText,
        ),
        (
            "profile.leader",
            text("ctrl+"),
            SettingError::InvalidIdentifier,
        ),
        ("logging.directory", text("logs"), SettingError::NotAbsolute),
        (
            "logging.directory",
            Value::Bool(false),
            SettingError::WrongType(ValueKind::Path),
        ),
        (
            "frontend.gui.corner-radius",
            Value::Integer(17),
            SettingError::OutOfRange { min: 0, max: 16 },
        ),
    ];
    for (key, value, expected) in cases {
        assert_eq!(settings.set(key, value), Err(expected), "{key}");
    }
    assert_eq!(settings, Settings::default());
}

#[test]
fn set_accepts_valid_values() {
    let mut settings = Settings::default();
    settings.set("startup.mode", text("dev")).unwrap();
    settings.set("startup.frontend", text("gui")).unwrap();
    settings.set("appearance.theme", text("gruvbox")).unwrap();
    settings
        .set("appearance.theme", text("meu-tema-2"))
        .unwrap();
    settings.set("profile.leader", text("ctrl+space")).unwrap();
    settings
        .set("appearance.font-size", Value::Integer(72))
        .unwrap();
    settings
        .set("saving.autosave", text("after-delay"))
        .unwrap();
    assert_eq!(settings.startup.mode, Mode::Development);
    assert_eq!(settings.startup.frontend, Presentation::Gui);
    assert_eq!(settings.appearance.theme, "meu-tema-2");
    assert_eq!(settings.profile.leader, "ctrl+space");
    assert_eq!(settings.appearance.font_size, 72);
    assert!(settings.validate().is_empty());
}

#[test]
fn rulers_are_sorted_deduplicated_and_bounded() {
    let mut settings = Settings::default();
    settings
        .set("text.rulers", Value::Integers(vec![100, 80, 100]))
        .unwrap();
    assert_eq!(settings.text.rulers, [80, 100]);
    assert_eq!(
        settings.set("text.rulers", Value::Integers(vec![0])),
        Err(SettingError::OutOfRange { min: 1, max: 400 })
    );
    assert_eq!(
        settings.set("text.rulers", Value::Integers((1..=9).collect())),
        Err(SettingError::TooMany { max: 8 })
    );
    assert_eq!(settings.text.rulers, [80, 100]);
}

#[test]
fn optional_values_are_cleared_with_empty_text() {
    let mut settings = Settings::default();
    let dir = absolute("rte-logs");
    settings
        .set("logging.directory", Value::Path(dir.clone()))
        .unwrap();
    assert_eq!(settings.logging.directory, Some(dir.clone()));
    assert_eq!(settings.get("logging.directory"), Some(Value::Path(dir)));
    settings.set("logging.directory", text("")).unwrap();
    assert_eq!(settings.logging.directory, None);

    settings.set("profile.custom-name", text("meu")).unwrap();
    assert_eq!(settings.profile.custom_name.as_deref(), Some("meu"));
    settings.set("profile.custom-name", text("")).unwrap();
    assert_eq!(settings.profile.custom_name, None);
}

#[test]
fn layout_keys_store_only_differences_from_the_mode_default() {
    let mut settings = Settings::default();
    let key = layout_key(Mode::Development, Region::BottomPanel);
    assert_eq!(key, "modes.dev.bottom-panel");
    let default = Mode::Development
        .default_regions()
        .contains(Region::BottomPanel);

    settings.set(&key, Value::Bool(!default)).unwrap();
    assert_eq!(settings.get(&key), Some(Value::Bool(!default)));
    assert_eq!(settings.modes.layout.len(), 1);

    settings.set(&key, Value::Bool(default)).unwrap();
    assert!(settings.modes.layout.is_empty());

    let notices = layout_key(Mode::Focus, Region::Notices);
    assert_eq!(
        settings.set(&notices, Value::Bool(false)),
        Err(SettingError::RegionLocked(Region::Notices))
    );
    settings.set(&notices, Value::Bool(true)).unwrap();
    assert!(settings.modes.layout.is_empty());
    assert_eq!(
        settings.set("modes.zen.tabs", Value::Bool(true)),
        Err(SettingError::UnknownKey)
    );
}

#[test]
fn validate_reports_hand_built_violations() {
    let mut settings = Settings::default();
    settings.text.tab_width = 0;
    settings.appearance.theme = "Tema".to_owned();
    settings.logging.directory = Some(PathBuf::from("relativo"));
    settings.profile.keymap = Keymap::Custom;
    let hidden = LayoutOverride {
        mode: Mode::Minimal,
        region: Region::Notices,
        visible: false,
    };
    let tabs = LayoutOverride {
        mode: Mode::Minimal,
        region: Region::Tabs,
        visible: true,
    };
    settings.modes.layout = vec![hidden, tabs, tabs];

    let issues = settings.validate();
    let keys: Vec<_> = issues.iter().map(|(key, _)| key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "appearance.theme",
            "text.tab-width",
            "logging.directory",
            "modes.minimal.notices",
            "modes.minimal.tabs",
            "profile.custom-name",
        ]
    );
    assert_eq!(issues[3].1, SettingError::RegionLocked(Region::Notices));
    assert_eq!(issues[4].1, SettingError::Duplicate);
    assert_eq!(issues[5].1, SettingError::MissingCustomName);
}

#[test]
fn layers_apply_in_precedence_order_whatever_the_input_order() {
    let user = Layer::new(Source::User)
        .with("text.tab-width", Value::Integer(2))
        .with("startup.mode", text("write"));
    let workspace = Layer::new(Source::Workspace).with("text.tab-width", Value::Integer(8));
    let launch = Layer::from_launch(&LaunchOptions {
        mode: Some(Mode::Review),
        ..LaunchOptions::default()
    });

    let resolution = resolve([launch, workspace, user]);
    assert!(resolution.issues.is_empty());
    assert_eq!(resolution.settings.text.tab_width, 8);
    assert_eq!(resolution.settings.startup.mode, Mode::Review);
    assert_eq!(resolution.origin("text.tab-width"), Source::Workspace);
    assert_eq!(resolution.origin("startup.mode"), Source::Launch);
    assert_eq!(resolution.origin("text.word-wrap"), Source::Default);
}

#[test]
fn invalid_entries_are_reported_and_keep_the_previous_value() {
    let user = Layer::new(Source::User).with("text.tab-width", Value::Integer(2));
    let workspace = Layer::new(Source::Workspace)
        .with("text.tab-width", Value::Integer(99))
        .with("text.unknown", Value::Bool(true));

    let resolution = resolve([user, workspace]);
    assert_eq!(resolution.settings.text.tab_width, 2);
    assert_eq!(resolution.origin("text.tab-width"), Source::User);
    assert_eq!(resolution.issues.len(), 2);
    assert_eq!(resolution.issues[0].source, Source::Workspace);
    assert_eq!(resolution.issues[0].key, "text.tab-width");
    assert_eq!(resolution.issues[1].error, SettingError::UnknownKey);
}

#[test]
fn workspace_cannot_change_security_or_logging() {
    let user = Layer::new(Source::User).with("logging.level", text("debug"));
    let workspace = Layer::new(Source::Workspace)
        .with("security.external-processes", text("deny"))
        .with("logging.directory", text("/tmp/x"))
        .with("logging.level", text("trace"));

    let resolution = resolve([user, workspace]);
    assert_eq!(resolution.settings.logging.level, LogLevel::Debug);
    assert_eq!(resolution.settings.logging.directory, None);
    assert_eq!(resolution.settings.security, Settings::default().security);
    assert_eq!(resolution.issues.len(), 3);
    assert!(
        resolution
            .issues
            .iter()
            .all(|issue| issue.error == SettingError::UserOnly)
    );
}

#[test]
fn custom_profile_without_name_falls_back_to_the_default_profile() {
    let user = Layer::new(Source::User).with("profile.keymap", text("custom"));
    let resolution = resolve([user]);
    assert_eq!(resolution.settings.profile.keymap, Keymap::Classic);
    assert_eq!(resolution.origin("profile.keymap"), Source::Default);
    assert_eq!(resolution.issues.len(), 1);
    assert_eq!(resolution.issues[0].source, Source::User);
    assert_eq!(resolution.issues[0].error, SettingError::MissingCustomName);

    let named = Layer::new(Source::User)
        .with("profile.keymap", text("custom"))
        .with("profile.custom-name", text("meu-perfil"));
    let resolution = resolve([named]);
    assert!(resolution.issues.is_empty());
    assert_eq!(resolution.settings.profile.keymap, Keymap::Custom);
}

#[test]
fn launch_layer_holds_only_explicit_selections() {
    assert!(
        Layer::from_launch(&LaunchOptions::default())
            .entries()
            .is_empty()
    );
    let options = LaunchOptions {
        mode: Some(Mode::Debug),
        presentation: Some(Presentation::Gui),
        keymap: Some(Keymap::Helix),
        path: None,
    };
    let resolution = resolve([Layer::from_launch(&options)]);
    let preferences = resolution.settings.preferences();
    assert_eq!(preferences, Preferences::default().resolve(&options));
}

#[test]
fn logging_policy_follows_settings() {
    let home = absolute("home");
    let environment = Environment {
        state_home: None,
        home: Some(&home),
    };
    let default = LoggingPolicy::configure(&LoggingSettings::default(), environment).unwrap();
    assert_eq!(default, LoggingPolicy::resolve(None, Some(&home)).unwrap());
    assert!(default.directory.starts_with(&home));
    assert!(!default.record_paths);

    let custom = LoggingSettings {
        level: LogLevel::Trace,
        directory: Some(absolute("logs-rte")),
        retention_days: 3,
        max_file_mib: 1,
        record_paths: true,
    };
    let policy = LoggingPolicy::configure(&custom, Environment::default()).unwrap();
    assert_eq!(policy.directory, absolute("logs-rte"));
    assert_eq!(policy.level, LogLevel::Trace);
    assert_eq!((policy.retention_days, policy.max_file_mib), (3, 1));
    assert!(policy.record_paths);

    let relative = LoggingSettings {
        directory: Some(PathBuf::from("logs")),
        ..LoggingSettings::default()
    };
    assert_eq!(
        LoggingPolicy::configure(&relative, environment),
        Err(ConfigurationError::LogDirectoryNotAbsolute)
    );
}

#[test]
fn application_uses_resolved_settings_and_layout() {
    let mut settings = Settings::default();
    settings.set("startup.mode", text("dev")).unwrap();
    let region = Region::BottomPanel;
    let visible = !Mode::Review.default_regions().contains(region);
    settings
        .set(&layout_key(Mode::Review, region), Value::Bool(visible))
        .unwrap();
    let options = LaunchOptions {
        mode: Some(Mode::Review),
        ..LaunchOptions::default()
    };
    let logging = LoggingPolicy::resolve(Some(&std::env::temp_dir()), None).unwrap();

    let app = Application::configured(options, settings.clone(), logging, SessionId::from_raw(7));
    assert_eq!(app.preferences.mode, Mode::Review);
    assert_eq!(app.state.mode(), Mode::Review);
    assert_eq!(app.state.modes().is_visible(region), visible);
    assert_eq!(app.settings, settings);
}

#[test]
fn error_messages_never_echo_the_rejected_value() {
    let mut settings = Settings::default();
    let secret = "/home/segredo/logs";
    let error = settings
        .set("logging.directory", text(&secret[1..]))
        .unwrap_err();
    assert!(!error.to_string().contains("segredo"));
    let error = settings
        .set("appearance.theme", text("Segredo"))
        .unwrap_err();
    assert!(!error.to_string().contains("Segredo"));
}
