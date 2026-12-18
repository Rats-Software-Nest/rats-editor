use std::{
    ffi::OsStr,
    process::{Command, Output},
};

fn rte(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rte"))
        .env("XDG_STATE_HOME", std::env::temp_dir())
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn help_and_version_write_stdout_and_exit_successfully() {
    let help = rte(["--help"]);
    assert_eq!(help.status.code(), Some(0));
    assert!(help.stderr.is_empty());
    assert_eq!(help.stdout, rte(["-h"]).stdout);
    let help = String::from_utf8(help.stdout).unwrap();
    for expected in [
        "Uso: rte",
        "--minimal",
        "--focus",
        "--dev",
        "--write",
        "--review",
        "--worktree",
        "--debug",
        "--assist",
        "--tui",
        "--gui",
        "--keymap",
        "Exemplos",
    ] {
        assert!(help.contains(expected), "{expected}");
    }

    for flag in ["--version", "-V"] {
        let version = rte([flag]);
        assert_eq!(version.status.code(), Some(0));
        assert_eq!(
            version.stdout,
            format!("rte {}\n", env!("CARGO_PKG_VERSION")).as_bytes()
        );
        assert!(version.stderr.is_empty());
    }
}

#[test]
fn valid_launches_reach_the_selected_frontend() {
    for (args, frontend) in [
        (&[][..], "TUI"),
        (&["."], "TUI"),
        (&["arquivo.txt"], "TUI"),
        (&["-m", "arquivo.txt"], "TUI"),
        (&["--minimal", "arquivo.txt"], "TUI"),
        (&["-m", "--tui", "arquivo.txt"], "TUI"),
        (&["-m", "--gui", "arquivo.txt"], "GUI"),
        (&["--", "--version"], "TUI"),
    ] {
        let out = rte(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains(&format!("frontend {frontend}")));
    }
}

#[test]
fn argument_errors_are_distinct_and_do_not_echo_private_values() {
    for (args, diagnostic) in [
        (&["--gui", "--tui"][..], "frontend"),
        (&["-m", "--focus"], "modo"),
        (&["--keymap", "--gui"], "falta um valor"),
        (&["--keymap", "private-value"], "perfil inválido"),
        (&["--token=private-value"], "argumento 1"),
        (&["file", "private-value"], "apenas um caminho"),
    ] {
        let out = rte(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8(out.stderr).unwrap();
        assert!(stderr.contains(diagnostic), "{stderr}");
        assert!(stderr.contains("rte --help"));
        assert!(!stderr.contains("private-value"));
    }
}

#[test]
fn only_launch_requires_a_state_directory() {
    for (args, status) in [(&[][..], 1), (&["--help"], 0), (&["--version"], 0)] {
        let out = Command::new(env!("CARGO_BIN_EXE_rte"))
            .env_remove("HOME")
            .env_remove("XDG_STATE_HOME")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(status));
        if status == 1 {
            assert!(String::from_utf8_lossy(&out.stderr).contains("XDG_STATE_HOME"));
        } else {
            assert!(out.stderr.is_empty());
        }
    }
}

#[cfg(unix)]
#[test]
fn does_not_treat_non_utf8_path_as_an_argument_error() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let path = OsString::from_vec(b"/arquivo-privado-\xff".to_vec());
    let out = rte(["--gui".into(), path]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.contains("frontend GUI"));
    assert!(!stderr.contains("arquivo-privado"));
}
