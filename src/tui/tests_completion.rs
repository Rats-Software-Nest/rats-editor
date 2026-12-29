//! Completar código (Frente N, parte 3).

use super::tests::{Fixture, key, screen};
use super::tests_lsp::{Fake, Log, received, start, until};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::{config::Permission, modes::Mode};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

type Answers = Arc<Mutex<HashMap<String, Value>>>;

fn ctrl() -> Modifiers {
    Modifiers {
        control: true,
        ..Modifiers::default()
    }
}

fn ready(fixture: &Fixture) -> (Viewer, Log, Answers) {
    let mut viewer = fixture.viewer(
        &fixture.project.path().join("src/main.rs"),
        Mode::Development,
    );
    let log = Log::default();
    let answers = Answers::default();
    viewer.lsp.enable(
        Box::new(Fake {
            log: log.clone(),
            diagnostics: json!([]),
            refuse: false,
            answers: answers.clone(),
        }),
        Permission::Ask,
    );
    viewer
        .lsp
        .set_program_finder(|_| Some(PathBuf::from("/usr/bin/rust-analyzer")));
    start(&mut viewer);
    until(&mut viewer, "didOpen", |_| {
        !received(&log, "textDocument/didOpen").is_empty()
    });
    (viewer, log, answers)
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

fn type_text(viewer: &mut Viewer, text: &str) {
    viewer.update(Event::Input(Input::Text(text.into())));
}

/// Leva o cursor ao fim da linha 1 (`\tprintln!("olá");`).
fn end_of_second_line(viewer: &mut Viewer) {
    key(viewer, Key::Down, Modifiers::default());
    key(viewer, Key::End, Modifiers::default());
}

fn items() -> Value {
    json!({
        "isIncomplete": false,
        "items": [
            { "label": "len", "kind": 2, "detail": "fn(&self) -> usize", "insertText": "len()" },
            { "label": "is_empty", "kind": 2, "insertText": "is_empty()" },
            { "label": "push", "kind": 2, "insertText": "push" }
        ]
    })
}

#[test]
fn ctrl_space_lists_filters_and_accepts() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), items());
    end_of_second_line(&mut viewer);
    type_text(&mut viewer, " ");
    key(&mut viewer, Key::Char(' '), ctrl());
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    assert_eq!(received(&log, "textDocument/completion").len(), 1);
    let (lines, _) = screen(&viewer, 80, 12);
    let all = lines.join("\n");
    assert!(
        all.contains("fn len") && all.contains("fn(&self) -> usize"),
        "{all}"
    );
    // Digitar "pu" deixa só `push`; uma letra que não casa com nada fecha.
    type_text(&mut viewer, "pu");
    let menu = viewer.completion.as_ref().expect("lista aberta");
    assert_eq!(menu.shown.len(), 1);
    assert_eq!(menu.item(0).label, "push");
    type_text(&mut viewer, "x");
    assert!(viewer.completion.is_none());
    key(&mut viewer, Key::Backspace, Modifiers::default());
    key(&mut viewer, Key::Char(' '), ctrl());
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert!(viewer.completion.is_none());
    assert!(
        text_of(&viewer).contains("println!(\"olá\"); push\n"),
        "{}",
        text_of(&viewer)
    );
    // Um Ctrl+Z desfaz a troca.
    key(&mut viewer, Key::Char('z'), ctrl());
    assert!(text_of(&viewer).contains("println!(\"olá\"); pu\n"));
}

#[test]
fn trigger_character_opens_the_list_and_arrows_choose() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), items());
    end_of_second_line(&mut viewer);
    type_text(&mut viewer, " v");
    assert!(received(&log, "textDocument/completion").is_empty());
    type_text(&mut viewer, ".");
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    // Ordem alfabética (sem `sortText`): is_empty, len, push.
    key(&mut viewer, Key::Down, Modifiers::default());
    key(&mut viewer, Key::Tab, Modifiers::default());
    assert!(
        text_of(&viewer).contains("; v.len()\n"),
        "{}",
        text_of(&viewer)
    );
    // Esc fecha sem mudar nada; o cursor andar para fora da palavra também.
    type_text(&mut viewer, ".");
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert!(viewer.completion.is_none());
    type_text(&mut viewer, ".");
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    key(&mut viewer, Key::Left, Modifiers::default());
    assert!(viewer.completion.is_none());
}

#[test]
fn text_edits_and_additional_edits_apply_together() {
    let fixture = Fixture::new();
    let (mut viewer, _log, answers) = ready(&fixture);
    end_of_second_line(&mut viewer);
    type_text(&mut viewer, " fo");
    // Linha 1 é "\tprintln!(\"olá\"); fo": em UTF-8 (o "á" ocupa dois
    // bytes), "fo" começa no 19.
    answers.lock().unwrap().insert(
        "textDocument/completion".into(),
        json!([{
            "label": "foo",
            "textEdit": {
                "range": { "start": { "line": 1, "character": 19 }, "end": { "line": 1, "character": 21 } },
                "newText": "foo()"
            },
            "additionalTextEdits": [{
                "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 0 } },
                "newText": "use x::foo;\n"
            }]
        }]),
    );
    key(&mut viewer, Key::Char(' '), ctrl());
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    // Uma letra digitada antes de aceitar entra na troca.
    type_text(&mut viewer, "o");
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(
        text_of(&viewer),
        "use x::foo;\nfn main() {\n\tprintln!(\"olá\"); foo()\n}\n"
    );
    key(&mut viewer, Key::Char('z'), ctrl());
    assert_eq!(
        text_of(&viewer),
        "fn main() {\n\tprintln!(\"olá\"); foo\n}\n"
    );
}

#[test]
fn empty_and_stale_answers() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), json!(null));
    key(&mut viewer, Key::Char(' '), ctrl());
    until(&mut viewer, "aviso", |viewer| viewer.message.is_some());
    assert_eq!(viewer.message.as_deref(), Some("Nenhuma sugestão aqui."));
    // Resposta que chega depois de o cursor sair do lugar é descartada.
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), items());
    key(&mut viewer, Key::Char(' '), ctrl());
    key(&mut viewer, Key::Down, Modifiers::default());
    until(&mut viewer, "pedido", |_| {
        received(&log, "textDocument/completion").len() == 2
    });
    for _ in 0..20 {
        viewer.update(Event::Tick);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(viewer.completion.is_none());
}

#[test]
fn esc_before_the_answer_keeps_the_list_closed() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), items());
    key(&mut viewer, Key::Char(' '), ctrl());
    key(&mut viewer, Key::Escape, Modifiers::default());
    until(&mut viewer, "pedido", |_| {
        received(&log, "textDocument/completion").len() == 1
    });
    for _ in 0..20 {
        viewer.update(Event::Tick);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(viewer.completion.is_none());
}

#[test]
fn deleting_before_the_request_asks_again_and_focus_elsewhere_closes() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/completion".into(), items());
    end_of_second_line(&mut viewer);
    type_text(&mut viewer, " pu");
    key(&mut viewer, Key::Char(' '), ctrl());
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    key(&mut viewer, Key::Backspace, Modifiers::default());
    until(&mut viewer, "novo pedido", |viewer| {
        received(&log, "textDocument/completion").len() == 2 && viewer.completion.is_some()
    });
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert!(
        text_of(&viewer).contains("; push\n"),
        "{}",
        text_of(&viewer)
    );
    // Com o explorador em foco, a lista fecha e as setas voltam a ele.
    type_text(&mut viewer, ".");
    until(&mut viewer, "lista", |viewer| viewer.completion.is_some());
    key(&mut viewer, Key::Char('e'), ctrl());
    assert!(viewer.completion.is_none());
}
