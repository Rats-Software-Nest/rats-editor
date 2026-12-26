use rte_core::{
    app::Application,
    app::InitializationError,
    cli::{Action, LaunchOptions, parse},
    config::{LoggingPolicy, Preferences},
    error::{ArgumentError, ConfigurationError},
    frontend::Presentation,
    keymap::Keymap,
    modes::Mode,
};
use std::{ffi::OsString, path::PathBuf};

fn parse_strings(args: &[&str]) -> Result<Action, ArgumentError> {
    parse(args.iter().map(OsString::from))
}

fn launch(args: &[&str]) -> LaunchOptions {
    match parse_strings(args).unwrap() {
        Action::Launch(options) => options,
        action => panic!("esperava lançamento, recebi {action:?}"),
    }
}

#[test]
fn eight_mode_aliases_select_the_same_mode() {
    for (long, short, mode) in [
        ("--minimal", "-m", Mode::Minimal),
        ("--focus", "-f", Mode::Focus),
        ("--dev", "-d", Mode::Development),
        ("--write", "-w", Mode::Writing),
        ("--review", "-r", Mode::Review),
        ("--worktree", "-t", Mode::Worktree),
        ("--debug", "-b", Mode::Debug),
        ("--assist", "-a", Mode::Assisted),
    ] {
        let expected = launch(&[long]);
        assert_eq!(expected.mode, Some(mode));
        assert_eq!(launch(&[short]), expected);
    }
}

#[test]
fn parses_each_frontend_and_keymap_independently_of_mode_and_path() {
    for (frontend, presentation) in [("--gui", Presentation::Gui), ("--tui", Presentation::Tui)] {
        for (value, keymap) in [
            ("classic", Keymap::Classic),
            ("vim", Keymap::Vim),
            ("helix", Keymap::Helix),
            ("emacs", Keymap::Emacs),
            ("custom", Keymap::Custom),
        ] {
            let options = launch(&["arquivo.txt", "-w", frontend, "--keymap", value]);
            assert_eq!(options.presentation, Some(presentation));
            assert_eq!(options.keymap, Some(keymap));
            assert_eq!(options.mode, Some(Mode::Writing));
            assert_eq!(options.path, Some(PathBuf::from("arquivo.txt")));
            assert_eq!(
                launch(&["arquivo.txt", "-w", frontend, &format!("--keymap={value}")]),
                options,
            );
        }
    }
}

#[test]
fn rejects_conflicts_within_each_dimension() {
    for (flags, group) in [
        (&["-m", "-f"][..], "modo"),
        (&["--minimal", "-m"], "modo"),
        (&["--tui", "--gui"], "frontend"),
        (&["--gui", "--gui"], "frontend"),
        (&["--keymap", "vim", "--keymap=helix"], "perfil"),
    ] {
        assert_eq!(parse_strings(flags), Err(ArgumentError::Conflict(group)));
    }
}

#[test]
fn rejects_malformed_arguments() {
    for (args, error) in [
        (
            &[".", "--unknown"][..],
            ArgumentError::UnknownOption { position: 2 },
        ),
        (&["--keymap"], ArgumentError::MissingValue("--keymap")),
        (&["--keymap="], ArgumentError::MissingValue("--keymap")),
        (&["--keymap", "--"], ArgumentError::MissingValue("--keymap")),
        (
            &["--keymap", "--gui"],
            ArgumentError::MissingValue("--keymap"),
        ),
        (&["--keymap", ""], ArgumentError::MissingValue("--keymap")),
        (&["--keymap", "invalid"], ArgumentError::InvalidKeymap),
        (&["one", "two"], ArgumentError::ExtraPath),
        (&["--", "one", "two"], ArgumentError::ExtraPath),
    ] {
        assert_eq!(parse_strings(args), Err(error), "{args:?}");
    }
}

#[test]
fn preserves_paths_and_the_end_of_options() {
    assert_eq!(launch(&[]), LaunchOptions::default());
    for (args, path) in [
        (&["."][..], "."),
        (&["notas da reunião.md"], "notas da reunião.md"),
        (
            &["projeto/subpasta/../arquivo.txt"],
            "projeto/subpasta/../arquivo.txt",
        ),
        (&["-"], "-"),
        (&["--", "--help"], "--help"),
        (&["--", "-m"], "-m"),
    ] {
        assert_eq!(launch(args).path, Some(PathBuf::from(path)));
    }
}

#[cfg(unix)]
#[test]
fn preserves_non_utf8_path_bytes() {
    use std::os::unix::ffi::OsStringExt;

    let path = OsString::from_vec(vec![b'a', 0xff]);
    let Action::Launch(options) = parse([path.clone()]).unwrap() else {
        panic!("esperava lançamento");
    };
    assert_eq!(options.path, Some(PathBuf::from(path)));

    let dash_path = OsString::from_vec(vec![b'-', 0xff]);
    let Action::Launch(options) = parse(["--".into(), dash_path.clone()]).unwrap() else {
        panic!("esperava lançamento");
    };
    assert_eq!(options.path, Some(PathBuf::from(dash_path.clone())));
    assert_eq!(
        parse([dash_path]),
        Err(ArgumentError::UnknownOption { position: 1 })
    );
}

#[test]
fn help_and_version_aliases_select_information_without_launching() {
    for flag in ["--help", "-h"] {
        assert_eq!(parse_strings(&[flag]), Ok(Action::Help));
    }
    for flag in ["--version", "-V"] {
        assert_eq!(parse_strings(&[flag]), Ok(Action::Version));
    }
}

#[test]
fn initializes_default_state_without_opening_a_target() {
    let base = std::env::temp_dir();
    let logging = LoggingPolicy::resolve(Some(&base), None).unwrap();
    let mut app = Application::new(launch(&[]), Preferences::default(), logging);

    assert_eq!(app.preferences.mode, Mode::Minimal);
    assert_eq!(app.preferences.presentation, Presentation::Tui);
    assert_eq!(app.preferences.keymap, Keymap::Classic);
    assert_eq!(app.workspace.target, None);
    assert_eq!(app.logging.directory, base.join("rats/rats-editor/logs"));
    assert_eq!(
        app.start(),
        Err(InitializationError::FrontendUnavailable(Presentation::Tui))
    );
}

#[test]
fn explicit_options_override_only_the_corresponding_preference() {
    let defaults = Preferences {
        mode: Mode::Focus,
        presentation: Presentation::Gui,
        keymap: Keymap::Emacs,
    };
    let logging = LoggingPolicy::resolve(Some(&std::env::temp_dir()), None).unwrap();
    let mut app = Application::new(launch(&["-b", "missing/path"]), defaults, logging);

    assert_eq!(app.preferences.mode, Mode::Debug);
    assert_eq!(app.preferences.presentation, Presentation::Gui);
    assert_eq!(app.preferences.keymap, Keymap::Emacs);
    assert_eq!(app.workspace.target, Some(PathBuf::from("missing/path")));
    assert_eq!(
        app.start(),
        Err(InitializationError::FrontendUnavailable(Presentation::Gui))
    );
}

#[test]
fn resolves_absolute_logging_paths_without_creating_storage() {
    let base = std::env::temp_dir().join(format!("rte-phase-a-{}", std::process::id()));
    let home = base.join("home");
    let state = base.join("state");
    let policy = LoggingPolicy::resolve(Some(&state), Some(&home)).unwrap();
    assert_eq!(policy.directory, state.join("rats/rats-editor/logs"));

    for relative in ["", "relative"] {
        let path = PathBuf::from(relative);
        let policy = LoggingPolicy::resolve(Some(&path), Some(&home)).unwrap();
        assert_eq!(
            policy.directory,
            home.join(".local/state/rats/rats-editor/logs")
        );
        assert_eq!(
            LoggingPolicy::resolve(Some(&path), Some(&path)),
            Err(ConfigurationError::StateDirectoryUnavailable),
        );
    }
    assert!(
        !base.exists(),
        "resolver o caminho não deve criar diretórios"
    );
}
