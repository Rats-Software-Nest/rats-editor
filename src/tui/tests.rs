//! Retratos de tela do visualizador com o backend de testes do Ratatui (K.12).

use super::*;
use crate::platform::settings_files::load_settings;
use ratatui::{
    Terminal,
    backend::{Backend, TestBackend},
};
use rats_input::{Chord, Key, Modifiers};
use rte_core::{cli::LaunchOptions, config::LoggingPolicy, modes::Mode};
use std::{fs, path::Path};

pub(super) struct Fixture {
    _home: tempfile::TempDir,
    pub(super) project: tempfile::TempDir,
    pub(super) dirs: Directories,
}

impl Fixture {
    pub(super) fn new() -> Self {
        let home = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        fs::create_dir(project.path().join(".git")).unwrap();
        fs::create_dir(project.path().join("src")).unwrap();
        fs::write(
            project.path().join("src/main.rs"),
            "fn main() {\n\tprintln!(\"olá\");\n}\n",
        )
        .unwrap();
        fs::write(project.path().join("README.md"), "# Projeto\n").unwrap();
        let dirs = Directories::under(home.path());
        Self {
            _home: home,
            project,
            dirs,
        }
    }

    pub(super) fn viewer(&self, path: &Path, mode: Mode) -> Viewer {
        let options = LaunchOptions {
            path: Some(path.to_path_buf()),
            mode: Some(mode),
            ..LaunchOptions::default()
        };
        let root = startup::workspace_for(&options);
        let loaded = load_settings(&self.dirs, root.as_deref(), &options);
        let logging = LoggingPolicy {
            directory: self.dirs.state.join("logs"),
            ..LoggingPolicy::from_environment().unwrap()
        };
        let mut app = startup::build(
            options,
            &loaded,
            logging,
            rte_core::app::SessionId::generate(),
            Some(&self.dirs),
        )
        .unwrap();
        let access = startup::access_policy(&app, root.as_deref());
        let mut texts = Texts::new(&app.settings);
        for outcome in startup::load_pending(&mut app.state, &mut FsStore::new(), &access).unwrap()
        {
            if let Opened::Loaded(id, bytes) = outcome {
                texts.loaded(id, &bytes);
            }
        }
        app.start_with(|_| Ok(())).unwrap();
        let mut viewer = Viewer::new(app, texts, root, Some(self.dirs.clone()));
        viewer.set_color_depth(ColorDepth::TrueColor);
        viewer
    }
}

/// Buffer de células do desenho, para conferir cores.
pub(super) fn screen_buffer(viewer: &Viewer, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| viewer.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

pub(super) fn screen(
    viewer: &Viewer,
    width: u16,
    height: u16,
) -> (Vec<String>, Option<(u16, u16)>) {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| viewer.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let lines = (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol().to_owned())
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect();
    let cursor = terminal
        .backend_mut()
        .get_cursor_position()
        .ok()
        .map(|p| (p.x, p.y));
    (lines, cursor)
}

pub(super) fn key(viewer: &mut Viewer, key: Key, modifiers: Modifiers) -> Update {
    viewer.update(Event::Input(Input::Key(
        Chord { key, modifiers },
        KeyState::Press,
    )))
}

/// Digita `text` como o host do `rats-terminal`: para cada caractere, a tecla
/// (letra ASCII em minúsculas, com o Shift à parte) e depois o texto.
pub(super) fn typed(viewer: &mut Viewer, text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            key(viewer, Key::Enter, Modifiers::default());
            continue;
        }
        let shift = ch.is_ascii_uppercase();
        key(
            viewer,
            Key::Char(ch.to_ascii_lowercase()),
            Modifiers {
                shift,
                ..Modifiers::default()
            },
        );
        viewer.update(Event::Input(Input::Text(ch.to_string())));
    }
}

pub(super) fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Modifiers::default()
    }
}

#[test]
fn minimal_mode_shows_only_the_text() {
    let fixture = Fixture::new();
    let viewer = fixture.viewer(&fixture.project.path().join("src/main.rs"), Mode::Minimal);
    let (lines, cursor) = screen(&viewer, 60, 8);
    let all = lines.join("\n");
    assert_eq!(lines[0], " fn main() {", "{all}");
    // Tabulação expandida até a coluna 4.
    assert_eq!(lines[1], "     println!(\"olá\");", "{all}");
    assert_eq!(cursor, Some((1, 0)));
}

#[test]
fn dev_mode_shows_tabs_line_numbers_and_status() {
    let fixture = Fixture::new();
    let viewer = fixture.viewer(
        &fixture.project.path().join("src/main.rs"),
        Mode::Development,
    );
    // Estreito demais para o explorador.
    let (lines, cursor) = screen(&viewer, 39, 8);
    let all = lines.join("\n");
    assert!(lines[0].contains("main.rs"), "{all}");
    assert!(lines[1].starts_with(" 1 fn main() {"), "{all}");
    assert!(lines[7].contains("Ln 1, Col 1"), "{all}");
    assert!(cursor.is_some());
}

#[test]
fn dev_mode_shows_the_explorer_and_opens_files_from_it() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    let (lines, _) = screen(&viewer, 80, 10);
    let all = lines.join("\n");
    assert!(all.contains("README.md"), "{all}");
    assert!(all.contains("▸ src"), "{all}");

    key(&mut viewer, Key::Char('e'), ctrl());
    assert!(matches!(
        viewer.interface.focus(&viewer.app.state),
        Focus::Panel(PanelId::Explorer)
    ));
    // Linhas: README.md, src. Desce até src, expande, desce até main.rs e abre.
    key(&mut viewer, Key::Down, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    key(&mut viewer, Key::Down, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(viewer.app.state.documents().len(), 2);
    assert!(matches!(
        viewer.interface.focus(&viewer.app.state),
        Focus::Editor
    ));
    let (lines, _) = screen(&viewer, 80, 10);
    let all = lines.join("\n");
    assert!(all.contains("fn main()"), "{all}");
}

#[test]
fn moves_the_cursor_and_scrolls() {
    let fixture = Fixture::new();
    let long: String = (1..=100).map(|n| format!("linha {n}\n")).collect();
    let path = fixture.project.path().join("longo.txt");
    fs::write(&path, long).unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Development);
    screen(&viewer, 39, 12);
    key(&mut viewer, Key::End, ctrl());
    let (lines, cursor) = screen(&viewer, 39, 12);
    let all = lines.join("\n");
    assert!(all.contains("100 linha 100"), "{all}");
    assert!(cursor.is_some());
    key(&mut viewer, Key::Home, ctrl());
    let (lines, _) = screen(&viewer, 39, 12);
    assert!(lines[1].starts_with("   1 linha 1"), "{}", lines.join("\n"));
}

#[test]
fn quitting_saves_the_session_and_exits() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Focus);
    assert_eq!(key(&mut viewer, Key::Char('q'), ctrl()), Update::Exit);
    viewer.shutdown();
    let saved = crate::platform::session_file::load_session(&fixture.dirs.session_file());
    assert_eq!(saved.mode, Some(Mode::Focus));
    assert_eq!(saved.documents.len(), 1);
}

#[test]
fn closing_asks_again_when_there_are_unsaved_changes() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    let id = viewer.app.state.active().unwrap();
    viewer
        .texts
        .edit(&mut viewer.app.state, id, |editor| editor.insert("x"))
        .unwrap();
    key(&mut viewer, Key::Char('w'), ctrl());
    assert_eq!(viewer.app.state.documents().len(), 1);
    let (lines, _) = screen(&viewer, 100, 10);
    assert!(
        lines.join("\n").contains("Fechar sem salvar"),
        "{}",
        lines.join("\n")
    );
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert_eq!(viewer.app.state.documents().len(), 1);
    assert!(viewer.dialog.is_none());
    key(&mut viewer, Key::Char('w'), ctrl());
    key(&mut viewer, Key::Char('w'), ctrl());
    assert!(viewer.app.state.documents().is_empty());
    let (lines, _) = screen(&viewer, 60, 10);
    assert!(lines.join("\n").contains("Nenhum documento aberto"));
}

#[test]
fn hides_bidirectional_controls() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("trojan.rs");
    fs::write(&path, "let a = \"\u{202E}x\";\n").unwrap();
    let viewer = fixture.viewer(&path, Mode::Minimal);
    let (lines, _) = screen(&viewer, 40, 6);
    assert!(lines[0].contains("\"·x\""), "{}", lines.join("\n"));
}

fn modified_readme(fixture: &Fixture) -> Viewer {
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    let id = viewer.app.state.active().unwrap();
    viewer
        .texts
        .edit(&mut viewer.app.state, id, |editor| editor.insert("x"))
        .unwrap();
    viewer
}

#[test]
fn holding_the_shortcut_does_not_confirm_the_discard() {
    let fixture = Fixture::new();
    let mut viewer = modified_readme(&fixture);
    key(&mut viewer, Key::Char('w'), ctrl());
    viewer.update(Event::Input(Input::Key(
        Chord {
            key: Key::Char('w'),
            modifiers: ctrl(),
        },
        KeyState::Repeat,
    )));
    assert_eq!(viewer.app.state.documents().len(), 1);
}

#[test]
fn enter_on_the_default_button_cancels_the_discard() {
    let fixture = Fixture::new();
    let mut viewer = modified_readme(&fixture);
    key(&mut viewer, Key::Char('w'), ctrl());
    // Outras teclas ficam no diálogo e não mexem no texto.
    typed(&mut viewer, "z");
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(viewer.app.state.documents().len(), 1);
    assert!(viewer.dialog.is_none());
    assert!(viewer.app.state.pending_confirmation().is_none());
    // O próximo Ctrl+W pede confirmação de novo em vez de descartar.
    key(&mut viewer, Key::Char('w'), ctrl());
    assert_eq!(viewer.app.state.documents().len(), 1);
    // Tab e setas escolhem o botão; Enter aciona o escolhido.
    key(&mut viewer, Key::Tab, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert!(viewer.app.state.documents().is_empty());
}

#[test]
fn the_dialog_is_drawn_over_the_text() {
    let fixture = Fixture::new();
    let mut viewer = modified_readme(&fixture);
    key(&mut viewer, Key::Char('w'), ctrl());
    let (lines, _) = screen(&viewer, 80, 12);
    let all = lines.join("\n");
    assert!(all.contains("╭─ Fechar documento"), "{all}");
    assert!(all.contains("[ Fechar sem salvar ]  [ Cancelar ]"), "{all}");
    assert!(all.contains("README.md"), "{all}");
    // Terminais minúsculos não quebram o desenho.
    screen(&viewer, 6, 2);
    screen(&viewer, 20, 4);
}

#[test]
fn the_wheel_scrolls_past_the_cursor() {
    let fixture = Fixture::new();
    let long: String = (1..=100).map(|n| format!("linha {n}\n")).collect();
    let path = fixture.project.path().join("longo.txt");
    fs::write(&path, long).unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    screen(&viewer, 40, 10);
    for _ in 0..5 {
        viewer.update(Event::Input(Input::Mouse {
            action: Mouse::Scroll {
                vertical: -1,
                horizontal: 0,
            },
            column: 0,
            row: 0,
            modifiers: Modifiers::default(),
        }));
    }
    let (lines, _) = screen(&viewer, 40, 10);
    assert!(lines[0].contains("linha 16"), "{}", lines.join("\n"));
    // Mover o cursor traz o texto de volta até ele.
    key(&mut viewer, Key::Down, Modifiers::default());
    let (lines, _) = screen(&viewer, 40, 10);
    assert!(lines[0].contains("linha 2"), "{}", lines.join("\n"));
}

#[test]
fn escape_dismisses_the_notice() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    viewer.interface.notify(Level::Error, "falhou algo");
    let (lines, _) = screen(&viewer, 60, 8);
    assert!(lines.join("\n").contains("falhou algo"));
    key(&mut viewer, Key::Escape, Modifiers::default());
    let (lines, _) = screen(&viewer, 60, 8);
    assert!(!lines.join("\n").contains("falhou algo"));
}

#[test]
fn a_narrow_terminal_keeps_focus_on_the_text() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    screen(&viewer, 36, 10);
    key(&mut viewer, Key::Char('e'), ctrl());
    assert!(matches!(
        viewer.interface.focus(&viewer.app.state),
        Focus::Editor
    ));
    let (lines, _) = screen(&viewer, 36, 10);
    assert!(lines.join("\n").contains("estreito"));
    // Explorador com o foco e a janela encolhida: as teclas voltam ao texto.
    screen(&viewer, 80, 10);
    key(&mut viewer, Key::Char('e'), ctrl());
    screen(&viewer, 36, 10);
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(viewer.app.state.documents().len(), 1);
    assert!(matches!(
        viewer.interface.focus(&viewer.app.state),
        Focus::Editor
    ));
}

#[test]
fn expanding_a_folder_again_shows_new_files() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    screen(&viewer, 80, 10);
    key(&mut viewer, Key::Char('e'), ctrl());
    key(&mut viewer, Key::Down, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default()); // expande src
    key(&mut viewer, Key::Enter, Modifiers::default()); // recolhe src
    fs::write(fixture.project.path().join("src/novo.rs"), "").unwrap();
    key(&mut viewer, Key::Enter, Modifiers::default()); // expande de novo
    let (lines, _) = screen(&viewer, 80, 10);
    assert!(lines.join("\n").contains("novo.rs"), "{}", lines.join("\n"));
}

#[test]
fn file_names_hide_direction_marks() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("fatura\u{202E}txt.exe");
    fs::write(&path, "x").unwrap();
    let viewer = fixture.viewer(&path, Mode::Development);
    let (lines, _) = screen(&viewer, 80, 10);
    let all = lines.join("\n");
    assert!(all.contains("fatura·txt.exe"), "{all}");
    assert!(!all.contains('\u{202E}'));
}
