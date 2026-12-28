//! Mouse e área de transferência (Frente K, parte 6).

use super::tests::{Fixture, ctrl, key, screen};
use super::*;
use rats_input::{Button, Key, Modifiers};
use rte_core::modes::Mode;

fn mouse(viewer: &mut Viewer, action: Mouse, column: u16, row: u16, modifiers: Modifiers) {
    viewer.update(Event::Input(Input::Mouse {
        action,
        column,
        row,
        modifiers,
    }));
}

fn click(viewer: &mut Viewer, column: u16, row: u16) {
    mouse(
        viewer,
        Mouse::Press(Button::Left),
        column,
        row,
        Modifiers::default(),
    );
    mouse(
        viewer,
        Mouse::Release(Button::Left),
        column,
        row,
        Modifiers::default(),
    );
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

fn selected(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.selected_text()
}

fn cursor_byte(viewer: &Viewer) -> usize {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.selection().head
}

/// Coluna e linha onde `needle` aparece na tela.
fn find(lines: &[String], needle: &str) -> (u16, u16) {
    for (row, line) in lines.iter().enumerate() {
        if let Some(byte) = line.find(needle) {
            return (line[..byte].chars().count() as u16, row as u16);
        }
    }
    panic!("{needle:?} fora da tela:\n{}", lines.join("\n"));
}

#[test]
fn clicking_places_the_cursor_and_dragging_selects() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    let (lines, _) = screen(&viewer, 60, 8);
    let (x, y) = find(&lines, "Projeto");
    click(&mut viewer, x, y);
    assert_eq!(cursor_byte(&viewer), 2);
    // Depois do fim da linha, o cursor vai para o fim dela.
    click(&mut viewer, 50, y);
    assert_eq!(cursor_byte(&viewer), "# Projeto".len());
    // Arrastar seleciona desde onde o botão foi apertado.
    mouse(
        &mut viewer,
        Mouse::Press(Button::Left),
        x,
        y,
        Modifiers::default(),
    );
    mouse(
        &mut viewer,
        Mouse::Drag(Button::Left),
        x + 3,
        y,
        Modifiers::default(),
    );
    mouse(
        &mut viewer,
        Mouse::Release(Button::Left),
        x + 3,
        y,
        Modifiers::default(),
    );
    assert_eq!(selected(&viewer), "Pro");
    // Shift+clique estende a seleção.
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };
    mouse(&mut viewer, Mouse::Press(Button::Left), x + 7, y, shift);
    assert_eq!(selected(&viewer), "Projeto");
    // Arrastar depois de soltar não mexe em nada.
    mouse(&mut viewer, Mouse::Release(Button::Left), x + 7, y, shift);
    mouse(
        &mut viewer,
        Mouse::Drag(Button::Left),
        x,
        y,
        Modifiers::default(),
    );
    assert_eq!(selected(&viewer), "Projeto");
}

#[test]
fn clicking_tabs_and_the_explorer() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    let (lines, _) = screen(&viewer, 100, 12);
    // Explorador: abrir "src" e depois "main.rs".
    let (x, y) = find(&lines, "▸ src");
    click(&mut viewer, x, y);
    let (lines, _) = screen(&viewer, 100, 12);
    let (x, y) = find(&lines, "main.rs");
    click(&mut viewer, x, y);
    assert_eq!(viewer.app.state.documents().len(), 2);
    assert!(matches!(
        viewer.interface.focus(&viewer.app.state),
        Focus::Editor
    ));
    assert!(text_of(&viewer).starts_with("fn main()"));
    // Clicar na aba do README volta para ele.
    let (lines, _) = screen(&viewer, 100, 12);
    let (x, y) = find(&lines, " README.md ");
    click(&mut viewer, x + 2, y);
    assert_eq!(text_of(&viewer), "# Projeto\n");
}

#[test]
fn clicking_a_dialog_button() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('x'), Modifiers::default());
    key(&mut viewer, Key::Char('w'), ctrl());
    let (lines, _) = screen(&viewer, 80, 12);
    // Clicar fora dos botões não faz nada.
    click(&mut viewer, 0, 0);
    assert!(viewer.dialog.is_some());
    let (x, y) = find(&lines, "[ Fechar sem salvar ]");
    click(&mut viewer, x + 3, y);
    assert!(viewer.app.state.documents().is_empty());
    assert!(viewer.dialog.is_none());
}

#[test]
fn copies_cuts_and_pastes() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    // Sem seleção, copiar avisa e não guarda nada.
    key(&mut viewer, Key::Char('c'), ctrl());
    assert!(viewer.clipboard.is_none());
    key(&mut viewer, Key::Char('v'), ctrl());
    let (lines, _) = screen(&viewer, 120, 8);
    assert!(
        lines.join("\n").contains("Ctrl+Shift+V"),
        "{}",
        lines.join("\n")
    );
    // Selecionar "# " e copiar.
    key(
        &mut viewer,
        Key::Right,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    key(
        &mut viewer,
        Key::Right,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    key(&mut viewer, Key::Char('c'), ctrl());
    assert_eq!(viewer.clipboard.as_deref(), Some("# "));
    key(&mut viewer, Key::End, Modifiers::default());
    key(&mut viewer, Key::Char('v'), ctrl());
    assert_eq!(text_of(&viewer), "# Projeto# \n");
    // Recortar tira o texto e guarda.
    key(&mut viewer, Key::Char('a'), ctrl());
    key(&mut viewer, Key::Char('x'), ctrl());
    assert_eq!(text_of(&viewer), "");
    assert_eq!(viewer.clipboard.as_deref(), Some("# Projeto# \n"));
}

#[test]
fn pasting_from_the_terminal() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    viewer.update(Event::Input(Input::Paste("Olá\r\nMundo\n".into())));
    assert_eq!(text_of(&viewer), "Olá\nMundo\n# Projeto\n");
    // Um passo só para desfazer.
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(text_of(&viewer), "# Projeto\n");
    // Campos de uma linha recebem só a primeira linha.
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('s'), ctrl());
    viewer.update(Event::Input(Input::Paste("notas.txt\noutra".into())));
    assert!(matches!(
        &viewer.dialog.as_ref().unwrap().kind,
        dialog::Modal::SaveAs { input, .. } if input == "notas.txt"
    ));
    key(&mut viewer, Key::Escape, Modifiers::default());
    key(&mut viewer, Key::Char('p'), ctrl());
    viewer.update(Event::Input(Input::Paste("READ\tME".into())));
    assert_eq!(viewer.interface.palette().unwrap().query(), "README");
}

#[test]
fn read_only_documents_refuse_pasting() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("latin1.txt");
    std::fs::write(&path, b"caf\xe9\n").unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    let before = text_of(&viewer);
    viewer.update(Event::Input(Input::Paste("x".into())));
    assert_eq!(text_of(&viewer), before);
}

#[test]
fn clicking_a_palette_result_picks_it() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('p'), ctrl());
    for ch in "main".chars() {
        key(&mut viewer, Key::Char(ch), Modifiers::default());
    }
    let (lines, _) = screen(&viewer, 80, 16);
    // Clicar na consulta não fecha a paleta.
    let (x, y) = find(&lines, "main");
    click(&mut viewer, x, y);
    assert!(viewer.interface.palette().is_some());
    let (x, y) = find(&lines, "main.rs");
    click(&mut viewer, x, y);
    assert!(viewer.interface.palette().is_none());
    assert!(text_of(&viewer).starts_with("fn main()"));
    // Fora da paleta, o clique só a fecha.
    key(&mut viewer, Key::Char('p'), ctrl());
    screen(&viewer, 80, 16);
    click(&mut viewer, 0, 15);
    assert!(viewer.interface.palette().is_none());
}

#[test]
fn dragging_past_the_bottom_never_scrolls_past_the_end() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    screen(&viewer, 40, 10);
    mouse(
        &mut viewer,
        Mouse::Press(Button::Left),
        1,
        0,
        Modifiers::default(),
    );
    for _ in 0..5 {
        mouse(
            &mut viewer,
            Mouse::Drag(Button::Left),
            5,
            30,
            Modifiers::default(),
        );
    }
    let id = viewer.app.state.active().unwrap();
    assert_eq!(viewer.scroll.get(&id).map_or(0, |(top, _)| *top), 0);
    assert_eq!(selected(&viewer), "# Projeto\n");
}

#[test]
fn pasting_keeps_its_own_undo_step_and_splits_on_carriage_returns() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('a'), Modifiers::default());
    viewer.update(Event::Input(Input::Paste("bc".into())));
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(text_of(&viewer), "a# Projeto\n");
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('s'), ctrl());
    viewer.update(Event::Input(Input::Paste("notas.txt\routra".into())));
    assert!(matches!(
        &viewer.dialog.as_ref().unwrap().kind,
        dialog::Modal::SaveAs { input, .. } if input == "notas.txt"
    ));
}
