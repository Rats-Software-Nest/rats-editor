//! Busca no arquivo (Frente L, L.1).

use super::tests::{Fixture, ctrl, key, screen, screen_buffer, typed};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::modes::Mode;
use std::fs;

fn plain() -> Modifiers {
    Modifiers::default()
}

fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Modifiers::default()
    }
}

fn alt() -> Modifiers {
    Modifiers {
        alt: true,
        ..Modifiers::default()
    }
}

fn selection(viewer: &Viewer) -> std::ops::Range<usize> {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.selection().range()
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

fn sample(fixture: &Fixture) -> std::path::PathBuf {
    let path = fixture.project.path().join("notas.txt");
    fs::write(&path, "gato Gato\ngatos gato\n").unwrap();
    path
}

#[test]
fn searches_incrementally_and_counts() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "ga");
    assert_eq!(selection(&viewer), 0..2);
    typed(&mut viewer, "to");
    assert_eq!(selection(&viewer), 0..4);
    let (lines, cursor) = screen(&viewer, 60, 6);
    let bar = lines.iter().find(|line| line.contains("Buscar:")).unwrap();
    assert!(bar.contains("Buscar: gato"), "{bar}");
    assert!(bar.contains("1 de 4"), "{bar}");
    // O cursor fica na consulta.
    assert_eq!(
        cursor.map(|(_, y)| y),
        Some(lines.iter().position(|l| l.contains("Buscar:")).unwrap() as u16)
    );
    // A digitação não chegou ao documento.
    assert_eq!(text_of(&viewer), "gato Gato\ngatos gato\n");
}

#[test]
fn steps_with_enter_and_f3_and_wraps() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(selection(&viewer), 5..9);
    key(&mut viewer, Key::Function(3), plain());
    assert_eq!(selection(&viewer), 10..14);
    key(&mut viewer, Key::Function(3), plain());
    assert_eq!(selection(&viewer), 16..20);
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(selection(&viewer), 0..4, "volta ao início");
    key(&mut viewer, Key::Function(3), shift());
    assert_eq!(selection(&viewer), 16..20, "volta ao fim");
    key(&mut viewer, Key::Enter, shift());
    assert_eq!(selection(&viewer), 10..14);
}

#[test]
fn options_toggle_with_alt() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "Gato");
    assert_eq!(selection(&viewer), 0..4, "sem diferenciar maiúsculas");
    key(&mut viewer, Key::Char('c'), alt());
    assert_eq!(selection(&viewer), 5..9);
    let (lines, _) = screen(&viewer, 60, 6);
    assert!(lines.join("\n").contains("1 de 1"), "{}", lines.join("\n"));
    key(&mut viewer, Key::Char('c'), alt());
    key(&mut viewer, Key::Char('w'), alt());
    // `gatos` não é palavra inteira.
    let (lines, _) = screen(&viewer, 60, 6);
    assert!(lines.join("\n").contains("de 3"), "{}", lines.join("\n"));
}

#[test]
fn no_match_restores_the_selection_and_says_so() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Right, plain());
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "cão");
    assert_eq!(selection(&viewer), 1..1);
    let (lines, _) = screen(&viewer, 60, 6);
    assert!(lines.join("\n").contains("Nenhum resultado"));
    key(&mut viewer, Key::Backspace, plain());
    key(&mut viewer, Key::Backspace, plain());
    key(&mut viewer, Key::Backspace, plain());
    assert_eq!(selection(&viewer), 1..1, "consulta vazia volta ao início");
}

#[test]
fn escape_keeps_the_selection_and_f3_repeats() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gatos");
    key(&mut viewer, Key::Escape, plain());
    assert!(viewer.find.is_none());
    assert_eq!(selection(&viewer), 10..15);
    let (lines, _) = screen(&viewer, 60, 6);
    assert!(!lines.join("\n").contains("Buscar:"));
    // Com a barra fechada, F3 repete a busca e digitar volta ao documento.
    key(&mut viewer, Key::Function(3), plain());
    assert_eq!(selection(&viewer), 10..15, "único resultado");
    typed(&mut viewer, "X");
    assert_eq!(text_of(&viewer), "gato Gato\nX gato\n");
    // Ctrl+F reabre com a seleção de uma linha como consulta.
    key(&mut viewer, Key::Home, shift());
    key(&mut viewer, Key::Char('f'), ctrl());
    assert_eq!(viewer.find.as_ref().unwrap().query, "X");
}

#[test]
fn edits_stay_out_while_the_bar_is_open() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    key(&mut viewer, Key::Delete, plain());
    key(&mut viewer, Key::Tab, plain());
    key(&mut viewer, Key::Char('x'), ctrl());
    key(&mut viewer, Key::Char('d'), ctrl());
    assert_eq!(text_of(&viewer), "gato Gato\ngatos gato\n");
    // Colar vai para a consulta, só a primeira linha.
    viewer.update(Event::Input(Input::Paste("Gato\nignorado".into())));
    assert_eq!(viewer.find.as_ref().unwrap().query, "Gato");
    // Movimentos continuam no texto.
    key(&mut viewer, Key::End, plain());
    assert_eq!(selection(&viewer), 9..9);
}

#[test]
fn highlights_visible_matches() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gato");
    let buffer = screen_buffer(&viewer, 60, 6);
    let underlined: String = (0..60)
        .filter_map(|x| {
            let cell = &buffer[(x, 0)];
            cell.modifier
                .contains(ratatui::style::Modifier::UNDERLINED)
                .then(|| cell.symbol().to_owned())
        })
        .collect();
    // A primeira ocorrência está selecionada; a segunda fica destacada.
    assert_eq!(underlined, "Gato");
}

#[test]
fn counts_large_files_in_steps() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("grande.txt");
    fs::write(&path, "abc ".repeat(400_000)).unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "abc");
    let id = viewer.app.state.active().unwrap();
    let mut rounds = 0;
    while !viewer
        .find_count(id, Duration::from_millis(1))
        .unwrap()
        .complete()
    {
        rounds += 1;
        assert!(rounds < 100_000);
    }
    let count = viewer.find_count(id, Duration::ZERO).unwrap();
    assert_eq!(count.matches.len(), find::COUNT_LIMIT, "para no limite");
}

#[test]
fn navigation_and_explorer_work_with_the_bar_open() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Development);
    screen(&viewer, 100, 10);
    let first = viewer.app.state.active().unwrap();
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('f'), ctrl());
    // Ctrl+Tab troca de documento com a barra aberta.
    key(&mut viewer, Key::Tab, ctrl());
    assert_eq!(viewer.app.state.active(), Some(first));
    // Com o explorador em foco, Enter e texto vão para ele, não para a barra.
    key(&mut viewer, Key::Char('e'), ctrl());
    typed(&mut viewer, "zz");
    assert_eq!(viewer.find.as_ref().unwrap().query, "");
    key(&mut viewer, Key::Char('e'), ctrl());
    typed(&mut viewer, "gato");
    assert_eq!(viewer.find.as_ref().unwrap().query, "gato");
}

#[test]
fn held_shortcuts_fire_once() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Char('c'), alt());
    for _ in 0..3 {
        viewer.update(Event::Input(Input::Key(
            rats_input::Chord {
                key: Key::Char('c'),
                modifiers: alt(),
            },
            KeyState::Repeat,
        )));
    }
    assert!(viewer.find.as_ref().unwrap().options.case_sensitive);
    // Enter segurado continua andando pelos resultados.
    viewer.update(Event::Input(Input::Key(
        rats_input::Chord {
            key: Key::Enter,
            modifiers: plain(),
        },
        KeyState::Repeat,
    )));
    assert_eq!(selection(&viewer), 10..14);
}

#[test]
fn counting_without_matches_respects_the_budget() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("grande.txt");
    fs::write(&path, "abc ".repeat(1_000_000)).unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "zz");
    let id = viewer.app.state.active().unwrap();
    viewer.find.as_ref().unwrap().count.replace(None);
    let count = viewer.find_count(id, Duration::ZERO).unwrap();
    assert!(!count.complete(), "um pedaço por chamada sem prazo");
    let mut rounds = 1;
    while !viewer.find_count(id, Duration::ZERO).unwrap().complete() {
        rounds += 1;
    }
    assert!(rounds > 10, "{rounds}");
    assert!(
        viewer
            .find_count(id, Duration::ZERO)
            .unwrap()
            .matches
            .is_empty()
    );
}

// --- Substituir (L.2) ---

#[test]
fn replaces_one_at_a_time_with_ctrl_h() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, "gato");
    // Tab vai para a substituição.
    key(&mut viewer, Key::Tab, plain());
    typed(&mut viewer, "cão");
    let (lines, cursor) = screen(&viewer, 80, 8);
    let joined = lines.join("\n");
    assert!(joined.contains("Substituir: cão"), "{joined}");
    let replace_row = lines
        .iter()
        .position(|l| l.contains("Substituir:"))
        .unwrap();
    assert_eq!(cursor.map(|(_, y)| y), Some(replace_row as u16));
    // Enter troca o resultado selecionado e seleciona o próximo.
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(text_of(&viewer), "cão Gato\ngatos gato\n");
    assert_eq!(selection(&viewer), 5..9);
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(text_of(&viewer), "cão cão\ngatos gato\n");
    // Cada troca é um passo de desfazer.
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(text_of(&viewer), "cão Gato\ngatos gato\n");
}

#[test]
fn replaces_all_in_one_undo_step() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Char('w'), alt());
    key(&mut viewer, Key::Tab, plain());
    typed(&mut viewer, "x");
    key(&mut viewer, Key::Char('a'), alt());
    assert_eq!(text_of(&viewer), "x x\ngatos x\n");
    let (lines, _) = screen(&viewer, 80, 8);
    assert!(lines.join("\n").contains("3 substituições"));
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(text_of(&viewer), "gato Gato\ngatos gato\n");
}

#[test]
fn regex_with_groups_and_syntax_errors() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('h'), ctrl());
    key(&mut viewer, Key::Char('r'), alt());
    typed(&mut viewer, "(g");
    let (lines, _) = screen(&viewer, 100, 8);
    let joined = lines.join("\n");
    assert!(joined.contains("Expressão inválida"), "{joined}");
    // Enter com a expressão inválida avisa e não mexe no texto.
    key(&mut viewer, Key::Enter, plain());
    assert_eq!(text_of(&viewer), "gato Gato\ngatos gato\n");
    typed(&mut viewer, r"\w+)(o)\b");
    key(&mut viewer, Key::Tab, plain());
    typed(&mut viewer, "$2$1");
    key(&mut viewer, Key::Char('a'), alt());
    assert_eq!(text_of(&viewer), "ogat oGat\ngatos ogat\n");
}

#[test]
fn read_only_documents_only_search() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("latin1.txt");
    fs::write(&path, b"gato \xe9 gato\n").unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, "gato");
    assert_eq!(selection(&viewer), 0..4, "busca funciona");
    key(&mut viewer, Key::Tab, plain());
    typed(&mut viewer, "x");
    key(&mut viewer, Key::Char('a'), alt());
    let (lines, _) = screen(&viewer, 100, 8);
    assert!(
        lines.join("\n").contains("somente leitura"),
        "{}",
        lines.join("\n")
    );
    assert!(text_of(&viewer).starts_with("gato "));
}

#[test]
fn ctrl_h_with_a_query_types_into_the_replacement() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Escape, plain());
    key(&mut viewer, Key::Char('h'), ctrl());
    typed(&mut viewer, "y");
    let bar = viewer.find.as_ref().unwrap();
    assert_eq!(bar.query, "gato");
    assert_eq!(bar.replace.as_deref(), Some("y"));
    // A substituição é lembrada ao reabrir.
    key(&mut viewer, Key::Escape, plain());
    key(&mut viewer, Key::Char('h'), ctrl());
    assert_eq!(viewer.find.as_ref().unwrap().replace.as_deref(), Some("y"));
}

#[test]
fn reopening_keeps_the_regex_and_ctrl_f_leaves_replace() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    key(&mut viewer, Key::Char('r'), alt());
    typed(&mut viewer, r"g\w+");
    // Ctrl+H com a barra aberta não troca a consulta pelo resultado.
    key(&mut viewer, Key::Char('h'), ctrl());
    let bar = viewer.find.as_ref().unwrap();
    assert_eq!(bar.query, r"g\w+");
    assert_eq!(bar.field, super::find::Field::Replace);
    // Ctrl+F fecha a substituição e volta para a consulta.
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "s");
    let bar = viewer.find.as_ref().unwrap();
    assert!(bar.replace.is_none());
    assert_eq!(bar.query, r"g\w+s");
    // Ao abrir de novo, a seleção vira expressão escapada.
    key(&mut viewer, Key::Escape, plain());
    key(&mut viewer, Key::Home, plain());
    key(&mut viewer, Key::End, shift());
    key(&mut viewer, Key::Char('f'), ctrl());
    assert_eq!(viewer.find.as_ref().unwrap().query, "gatos gato");
    key(&mut viewer, Key::Escape, plain());
    let path = fixture.project.path().join("ponto.txt");
    fs::write(&path, "a.b\n").unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    key(&mut viewer, Key::Char('r'), alt());
    key(&mut viewer, Key::Escape, plain());
    key(&mut viewer, Key::End, shift());
    key(&mut viewer, Key::Char('f'), ctrl());
    assert_eq!(viewer.find.as_ref().unwrap().query, r"a\.b");
}

#[test]
fn hidden_replace_row_sends_typing_to_the_query() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&sample(&fixture), Mode::Minimal);
    key(&mut viewer, Key::Char('f'), ctrl());
    typed(&mut viewer, "gato");
    key(&mut viewer, Key::Char('h'), ctrl());
    // Tela com duas linhas: a substituição não cabe.
    let (lines, _) = screen(&viewer, 60, 2);
    assert!(viewer.find_replace_hidden.get(), "{lines:?}");
    typed(&mut viewer, "s");
    key(&mut viewer, Key::Enter, plain());
    let bar = viewer.find.as_ref().unwrap();
    assert_eq!(bar.query, "gatos");
    assert_eq!(bar.replace.as_deref(), Some(""));
    assert_eq!(text_of(&viewer), "gato Gato\ngatos gato\n");
}
