//! Busca no projeto (Frente L, L.3).

use super::tests::{Fixture, ctrl, key, screen, typed};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::modes::Mode;
use std::fs;

fn plain() -> Modifiers {
    Modifiers::default()
}

fn alt() -> Modifiers {
    Modifiers {
        alt: true,
        ..Modifiers::default()
    }
}

fn ctrl_shift() -> Modifiers {
    Modifiers {
        control: true,
        shift: true,
        ..Modifiers::default()
    }
}

/// Espera a busca terminar, como os tiques fariam.
fn finish(viewer: &mut Viewer) {
    for _ in 0..2000 {
        viewer.update(Event::Tick);
        if viewer.project_search.running.is_none() {
            return;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    panic!("a busca não terminou");
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

#[test]
fn searches_the_project_and_opens_a_result() {
    let fixture = Fixture::new();
    fs::write(
        fixture.project.path().join("src/lib.rs"),
        "pub fn soma() {}\n\n    // println! aqui\n",
    )
    .unwrap();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), ctrl_shift());
    assert!(viewer.search_focused());
    typed(&mut viewer, "println");
    // Digitar vai para a consulta, não para o documento.
    assert_eq!(text_of(&viewer), "# Projeto\n");
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    let (lines, cursor) = screen(&viewer, 120, 20);
    let joined = lines.join("\n");
    assert!(joined.contains("BUSCAR NO PROJETO"), "{joined}");
    assert!(joined.contains("2 resultados em 2 arquivos"), "{joined}");
    assert!(joined.contains("src/lib.rs (1)"), "{joined}");
    assert!(joined.contains("src/main.rs (1)"), "{joined}");
    assert!(cursor.is_some());
    // Linhas: lib.rs, resultado, main.rs, resultado. A seta desce até o
    // resultado do main.rs e Enter abre o arquivo selecionando o texto.
    for _ in 0..3 {
        key(&mut viewer, Key::Down, plain());
    }
    key(&mut viewer, Key::Enter, plain());
    let id = viewer.app.state.active().unwrap();
    let document = viewer.app.state.document(id).unwrap();
    assert!(document.path().unwrap().ends_with("src/main.rs"));
    let editor = &viewer.texts.get(id).unwrap().editor;
    assert_eq!(editor.selected_text(), "println");
    assert!(!viewer.search_focused(), "o foco vai para o texto");
}

#[test]
fn options_rerun_and_escape_returns_to_the_text() {
    let fixture = Fixture::new();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), alt());
    typed(&mut viewer, "PROJETO");
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    assert_eq!(viewer.project_search.totals(), (1, 1));
    key(&mut viewer, Key::Char('c'), alt());
    finish(&mut viewer);
    assert_eq!(viewer.project_search.totals(), (0, 0));
    // Expressão inválida aparece no painel.
    key(&mut viewer, Key::Char('r'), alt());
    typed(&mut viewer, "(");
    key(&mut viewer, Key::Enter, plain());
    let (lines, _) = screen(&viewer, 120, 20);
    assert!(lines.join("\n").contains("Expressão inválida"));
    key(&mut viewer, Key::Escape, plain());
    assert!(!viewer.search_focused());
    // Teclas de edição com o painel em foco não mexem no documento.
    key(&mut viewer, Key::Char('f'), alt());
    key(&mut viewer, Key::Delete, plain());
    key(&mut viewer, Key::Tab, plain());
    assert_eq!(text_of(&viewer), "# Projeto\n");
    // Ctrl+S e outros atalhos continuam valendo.
    key(&mut viewer, Key::Char('w'), ctrl());
}

#[test]
fn clicking_a_result_opens_it() {
    let fixture = Fixture::new();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), ctrl_shift());
    typed(&mut viewer, "main");
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    let (lines, _) = screen(&viewer, 120, 20);
    let row = lines
        .iter()
        .position(|line| line.contains("fn main"))
        .unwrap();
    let column = lines[row].find("fn main").unwrap() as u16;
    viewer.update(Event::Input(Input::Mouse {
        action: Mouse::Press(rats_input::Button::Left),
        column,
        row: row as u16,
        modifiers: plain(),
    }));
    let id = viewer.app.state.active().unwrap();
    assert!(
        viewer
            .app
            .state
            .document(id)
            .unwrap()
            .path()
            .unwrap()
            .ends_with("src/main.rs")
    );
}

#[test]
fn needs_a_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let fixture = Fixture::new();
    let loose = dir.path().join("solto.txt");
    fs::write(&loose, "x\n").unwrap();
    let mut viewer = fixture.viewer(&loose, Mode::Development);
    key(&mut viewer, Key::Char('f'), alt());
    assert!(!viewer.search_focused());
}

#[test]
fn ctrl_shift_f_opens_the_panel_from_the_find_bar() {
    let fixture = Fixture::new();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), ctrl());
    assert!(viewer.find.is_some());
    key(&mut viewer, Key::Char('f'), ctrl_shift());
    assert!(viewer.search_focused());
}

#[test]
fn a_result_that_fails_to_open_selects_nothing() {
    let fixture = Fixture::new();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), alt());
    typed(&mut viewer, "main");
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    fs::remove_file(fixture.project.path().join("src/main.rs")).unwrap();
    key(&mut viewer, Key::Down, plain());
    key(&mut viewer, Key::Enter, plain());
    // O arquivo apagado não abre com texto; o README não ganha seleção.
    let readme_id = viewer.app.state.find_path(&readme).unwrap();
    assert_eq!(
        viewer.texts.get(readme_id).unwrap().editor.selected_text(),
        ""
    );
    assert!(viewer.message.is_some());
}

/// Busca `query` com o campo de substituição `replacement` pronto.
fn replace_setup(fixture: &Fixture, query: &str, replacement: &str) -> Viewer {
    fs::write(
        fixture.project.path().join("notas.txt"),
        "gato\ngato preto\n",
    )
    .unwrap();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&readme, Mode::Development);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), alt());
    typed(&mut viewer, query);
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, replacement);
    viewer
}

#[test]
fn replaces_in_closed_and_open_files() {
    let fixture = Fixture::new();
    let mut viewer = replace_setup(&fixture, "gato", "rato");
    fs::write(fixture.project.path().join("README.md"), "# gato\n").unwrap();
    // Reabre o README com o conteúdo novo e busca de novo.
    let readme = fixture.project.path().join("README.md");
    let mut viewer2 = fixture.viewer(&readme, Mode::Development);
    std::mem::swap(&mut viewer, &mut viewer2);
    drop(viewer2);
    screen(&viewer, 120, 20);
    key(&mut viewer, Key::Char('f'), alt());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Enter, plain());
    finish(&mut viewer);
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, "rato");
    let (lines, _) = screen(&viewer, 120, 20);
    let joined = lines.join("\n");
    assert!(joined.contains("[x] notas.txt (2)"), "{joined}");
    assert!(joined.contains("rato"), "{joined}");
    key(&mut viewer, Key::Char('a'), alt());
    let (lines, _) = screen(&viewer, 120, 20);
    assert!(lines.join("\n").contains("Substituir no projeto"));
    // Cancelar vem escolhido: Enter não troca nada.
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(
        fs::read_to_string(fixture.project.path().join("notas.txt")).unwrap(),
        "gato\ngato preto\n"
    );
    key(&mut viewer, Key::Char('a'), alt());
    key(&mut viewer, Key::Left, plain());
    key(&mut viewer, Key::Enter, plain());
    // O arquivo fechado foi gravado; o aberto recebeu a troca no texto.
    assert_eq!(
        fs::read_to_string(fixture.project.path().join("notas.txt")).unwrap(),
        "rato\nrato preto\n"
    );
    assert_eq!(text_of(&viewer), "# rato\n");
    assert_eq!(fs::read_to_string(&readme).unwrap(), "# gato\n");
    let message = viewer.message.clone().unwrap();
    assert!(message.contains("3 ocorrências trocadas"), "{message}");
    assert!(message.contains("1 aberto sem salvar"), "{message}");
    // Um Ctrl+Z desfaz a troca no documento aberto.
    finish(&mut viewer);
    viewer.interface.focus_editor();
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(text_of(&viewer), "# gato\n");
}

#[test]
fn excluded_and_changed_files_are_left_alone() {
    let fixture = Fixture::new();
    fs::write(fixture.project.path().join("outro.txt"), "gato\n").unwrap();
    let mut viewer = replace_setup(&fixture, "gato", "rato");
    // Linhas: notas.txt, 2 resultados, outro.txt, 1 resultado (ordem por nome:
    // notas.txt antes de outro.txt). Tira o notas.txt.
    key(&mut viewer, Key::Char('x'), alt());
    let (lines, _) = screen(&viewer, 120, 20);
    assert!(lines.join("\n").contains("[ ] notas.txt"));
    // O outro.txt muda depois da busca.
    std::thread::sleep(Duration::from_millis(20));
    fs::write(fixture.project.path().join("outro.txt"), "gato gato\n").unwrap();
    key(&mut viewer, Key::Char('a'), alt());
    key(&mut viewer, Key::Left, plain());
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(
        fs::read_to_string(fixture.project.path().join("notas.txt")).unwrap(),
        "gato\ngato preto\n"
    );
    assert_eq!(
        fs::read_to_string(fixture.project.path().join("outro.txt")).unwrap(),
        "gato gato\n"
    );
    let message = viewer.message.clone().unwrap();
    assert!(message.contains("mudou depois da busca"), "{message}");
}

#[test]
fn replace_needs_a_current_search() {
    let fixture = Fixture::new();
    let mut viewer = replace_setup(&fixture, "gato", "rato");
    // Muda a consulta sem buscar de novo.
    key(&mut viewer, Key::Tab, plain());
    typed(&mut viewer, "s");
    key(&mut viewer, Key::Char('a'), alt());
    assert!(viewer.dialog.is_none());
    assert!(
        viewer
            .message
            .as_deref()
            .unwrap()
            .contains("A consulta mudou")
    );
}

#[test]
fn a_short_panel_with_the_replace_field_draws_inside() {
    let fixture = Fixture::new();
    let viewer = replace_setup(&fixture, "gato", "rato");
    for height in 3..8 {
        screen(&viewer, 120, height);
    }
}
