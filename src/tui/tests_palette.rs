//! Paleta de comandos no terminal (Frente K, K.06).

use super::tests::{Fixture, ctrl, key, screen};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::modes::Mode;
use std::fs;

fn type_query(viewer: &mut Viewer, text: &str) {
    for ch in text.chars() {
        key(viewer, Key::Char(ch), Modifiers::default());
    }
}

#[test]
fn opens_project_files_by_name() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    key(&mut viewer, Key::Char('p'), ctrl());
    let (lines, _) = screen(&viewer, 100, 14);
    let all = lines.join("\n");
    assert!(all.contains("main.rs"), "{all}");
    assert!(all.contains("Arquivos abertos e recentes"), "{all}");
    type_query(&mut viewer, "main");
    let (lines, cursor) = screen(&viewer, 100, 14);
    let all = lines.join("\n");
    assert!(all.contains("src/main.rs"), "{all}");
    assert_eq!(viewer.palette_results().len(), 1);
    assert!(cursor.is_some());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert!(viewer.interface().palette().is_none());
    assert_eq!(viewer.app.state.documents().len(), 2);
    let (lines, _) = screen(&viewer, 100, 14);
    assert!(lines.join("\n").contains("fn main()"));
}

#[test]
fn runs_commands() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    key(&mut viewer, Key::Function(1), Modifiers::default());
    type_query(&mut viewer, "minimal");
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(viewer.app.state.mode(), Mode::Minimal);
    // Novo documento pela paleta ganha texto e foco, como o Ctrl+N.
    key(&mut viewer, Key::Function(1), Modifiers::default());
    type_query(&mut viewer, "novo documento");
    key(&mut viewer, Key::Enter, Modifiers::default());
    key(&mut viewer, Key::Char('x'), Modifiers::default());
    let id = viewer.app.state.active().unwrap();
    assert_eq!(viewer.texts.get(id).unwrap().editor.text(), "x");
}

#[test]
fn goes_to_a_line() {
    let fixture = Fixture::new();
    let long: String = (1..=100).map(|n| format!("linha {n}\n")).collect();
    let path = fixture.project.path().join("longo.txt");
    fs::write(&path, long).unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    screen(&viewer, 40, 10);
    key(&mut viewer, Key::Char('g'), ctrl());
    type_query(&mut viewer, "50:3");
    key(&mut viewer, Key::Enter, Modifiers::default());
    let id = viewer.app.state.active().unwrap();
    let editor = &viewer.texts.get(id).unwrap().editor;
    let cursor = editor.cursor();
    assert_eq!((cursor.line, cursor.column), (49, 2));
    let (lines, _) = screen(&viewer, 40, 10);
    assert!(lines.join("\n").contains("linha 50"));
}

#[test]
fn moves_through_results_and_closes() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    key(&mut viewer, Key::Function(1), Modifiers::default());
    key(&mut viewer, Key::Down, Modifiers::default());
    assert_eq!(viewer.interface().palette().unwrap().selected(), 1);
    key(&mut viewer, Key::Up, Modifiers::default());
    key(&mut viewer, Key::Up, Modifiers::default());
    assert!(viewer.interface().palette().unwrap().selected() > 1);
    key(&mut viewer, Key::Backspace, Modifiers::default());
    assert_eq!(viewer.interface().palette().unwrap().query(), "");
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert!(viewer.interface().palette().is_none());
    // Símbolos ainda não têm fonte de resultados.
    key(&mut viewer, Key::Char('p'), ctrl());
    type_query(&mut viewer, "@x");
    let (lines, _) = screen(&viewer, 100, 10);
    assert!(lines.join("\n").contains("Ainda indisponível"));
}

#[test]
fn commands_with_arguments_explain_why_they_wait() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    key(&mut viewer, Key::Function(1), Modifiers::default());
    type_query(&mut viewer, "layout.show-region");
    key(&mut viewer, Key::Enter, Modifiers::default());
    let (lines, _) = screen(&viewer, 120, 10);
    assert!(
        lines.join("\n").contains("precisa de argumentos"),
        "{}",
        lines.join("\n")
    );
}
