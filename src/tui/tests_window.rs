//! Comportamentos próprios da janela (Frente M).

use super::tests::{Fixture, ctrl, key, screen};
use super::*;
use rats_input::{Key, Modifiers};
use rats_runtime::{Clipboard, View};
use rte_core::modes::Mode;

fn window_viewer(fixture: &Fixture) -> Viewer {
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    viewer.set_window(true);
    viewer
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

#[test]
fn closing_the_window_asks_about_unsaved_changes() {
    let fixture = Fixture::new();
    let mut viewer = window_viewer(&fixture);
    assert!(!viewer.allow_window_close());
    viewer.update(Event::Input(Input::Text("x".into())));
    let update = viewer.update(Event::Input(Input::Close));
    assert!(!matches!(update, Update::Exit));
    let (lines, _) = screen(&viewer, 80, 12);
    assert!(viewer.dialog.is_some(), "{}", lines.join("\n"));
}

#[test]
fn closing_a_clean_window_exits() {
    let fixture = Fixture::new();
    let mut viewer = window_viewer(&fixture);
    let update = viewer.update(Event::Input(Input::Close));
    assert!(matches!(update, Update::Exit));
}

#[test]
fn ctrl_v_reads_the_system_clipboard() {
    let fixture = Fixture::new();
    let mut viewer = window_viewer(&fixture);
    key(&mut viewer, Key::Char('v'), ctrl());
    assert_eq!(viewer.take_clipboard_request(), Some(Clipboard::Read));
    viewer.update(Event::Input(Input::Paste("colado".into())));
    assert_eq!(text_of(&viewer), "colado# Projeto\n");
}

#[test]
fn the_letter_of_an_alt_shortcut_is_not_typed() {
    let fixture = Fixture::new();
    let mut viewer = window_viewer(&fixture);
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    // Alt+W não é atalho do editor, mas a letra também não entra.
    key(&mut viewer, Key::Char('w'), alt);
    viewer.update(Event::Input(Input::Text("w".into())));
    assert_eq!(text_of(&viewer), "# Projeto\n");
    // AltGr+E dá "€", que entra.
    key(&mut viewer, Key::Char('e'), alt);
    viewer.update(Event::Input(Input::Text("€".into())));
    assert_eq!(text_of(&viewer), "€# Projeto\n");
}

#[test]
fn the_title_follows_the_active_document() {
    use std::{cell::RefCell, rc::Rc};
    let fixture = Fixture::new();
    let mut viewer = window_viewer(&fixture);
    let titles = Rc::new(RefCell::new(Vec::<String>::new()));
    let sink = titles.clone();
    viewer.on_title(move |title| sink.borrow_mut().push(title.to_owned()));
    let project = fixture
        .project
        .path()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        titles.borrow().last().unwrap(),
        &format!("README.md — {project} — rte")
    );
    viewer.update(Event::Input(Input::Text("x".into())));
    assert_eq!(
        titles.borrow().last().unwrap(),
        &format!("● README.md — {project} — rte")
    );
    // Sem mudança, o título não é entregue de novo.
    let count = titles.borrow().len();
    viewer.update(Event::Tick);
    assert_eq!(titles.borrow().len(), count);
}
