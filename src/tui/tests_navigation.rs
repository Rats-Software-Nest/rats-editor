//! Hover e ir para a definição (Frente N, parte 2).

use super::tests::{Fixture, key, screen};
use super::tests_lsp::{Fake, Log, received, start, until};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::{config::Permission, modes::Mode};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs,
    sync::{Arc, Mutex},
};

type Answers = Arc<Mutex<HashMap<String, Value>>>;

fn alt() -> Modifiers {
    Modifiers {
        alt: true,
        ..Modifiers::default()
    }
}

/// Visualizador com o servidor simulado já iniciado e o documento aberto nele.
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

fn selection(viewer: &Viewer) -> std::ops::Range<usize> {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.selection().range()
}

#[test]
fn shows_the_documentation_until_the_next_key() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers.lock().unwrap().insert(
        "textDocument/hover".into(),
        json!({ "contents": { "kind": "markdown", "value": "```rust\nfn main()\n```\n\nPonto de entrada." } }),
    );
    // Cursor em "main" (linha 0, coluna 4): a posição vai em UTF-8.
    for _ in 0..4 {
        key(&mut viewer, Key::Right, Modifiers::default());
    }
    key(&mut viewer, Key::Char('k'), alt());
    until(&mut viewer, "hover", |viewer| viewer.hover.is_some());
    let asked = &received(&log, "textDocument/hover")[0];
    assert_eq!(asked["position"], json!({ "line": 0, "character": 4 }));
    let (lines, _) = screen(&viewer, 80, 12);
    let text = lines.join("\n");
    assert!(
        text.contains("fn main()") && text.contains("Ponto de entrada."),
        "{text}"
    );
    assert!(!text.contains("```"), "{text}");
    let row = |needle: &str| lines.iter().position(|line| line.contains(needle)).unwrap();
    assert!(
        row("fn main()") < row("Ponto de entrada."),
        "linhas separadas: {text}"
    );
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert!(viewer.hover.is_none());
    assert_eq!(selection(&viewer), 4..4, "Esc só fecha a caixa");
}

#[test]
fn an_empty_answer_says_so_and_an_old_one_is_dropped() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/hover".into(), Value::Null);
    key(&mut viewer, Key::Char('k'), alt());
    until(&mut viewer, "resposta vazia", |viewer| {
        viewer.message.is_some()
    });
    assert_eq!(viewer.message.as_deref(), Some("Nenhuma informação aqui."));

    // Uma resposta para um texto que mudou não abre a caixa.
    answers
        .lock()
        .unwrap()
        .insert("textDocument/hover".into(), json!({ "contents": "antigo" }));
    key(&mut viewer, Key::Char('k'), alt());
    viewer.update(Event::Input(Input::Text("x".into())));
    until(&mut viewer, "segundo hover", |_| {
        received(&log, "textDocument/hover").len() == 2
    });
    for _ in 0..20 {
        viewer.update(Event::Tick);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(viewer.hover.is_none());
}

#[test]
fn goes_to_the_definition_in_another_file_and_back() {
    let fixture = Fixture::new();
    let other = fixture.project.path().join("src/lib.rs");
    fs::write(&other, "// biblioteca\npub fn ajuda() {}\n").unwrap();
    let (mut viewer, log, answers) = ready(&fixture);
    answers.lock().unwrap().insert(
        "textDocument/definition".into(),
        json!([{
            "uri": crate::lsp::uri::from_path(&other),
            "range": { "start": { "line": 1, "character": 7 }, "end": { "line": 1, "character": 12 } }
        }, {
            "uri": crate::lsp::uri::from_path(&other),
            "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 1 } }
        }]),
    );
    key(&mut viewer, Key::Right, Modifiers::default());
    let main = viewer.app.state.active().unwrap();
    key(&mut viewer, Key::Function(12), Modifiers::default());
    until(&mut viewer, "definição", |viewer| {
        viewer.app.state.active() != Some(main)
    });
    assert_eq!(received(&log, "textDocument/definition").len(), 1);
    let active = viewer.app.state.active_document().unwrap();
    assert_eq!(active.path(), Some(other.as_path()));
    let line_start = "// biblioteca\n".len();
    assert_eq!(selection(&viewer), line_start + 7..line_start + 12);
    assert_eq!(
        viewer.message.as_deref(),
        Some("2 definições; mostrando a primeira.")
    );
    key(&mut viewer, Key::Char('b'), alt());
    assert_eq!(viewer.app.state.active(), Some(main));
    assert_eq!(selection(&viewer), 1..1);
    key(&mut viewer, Key::Char('b'), alt());
    assert_eq!(viewer.message.as_deref(), Some("Nenhum ponto anterior."));
}

#[test]
fn explains_when_there_is_no_server() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    key(&mut viewer, Key::Function(12), Modifiers::default());
    assert_eq!(
        viewer.message.as_deref(),
        Some("Nenhum servidor de linguagem para este arquivo.")
    );
    let mut viewer = fixture.viewer(&fixture.project.path().join("src/main.rs"), Mode::Minimal);
    key(&mut viewer, Key::Char('k'), alt());
    assert_eq!(
        viewer.message.as_deref(),
        Some("rust-analyzer não está em execução.")
    );
}

#[test]
fn late_answers_after_moving_the_cursor_are_dropped() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/hover".into(), json!({ "contents": "main" }));
    let main = viewer.app.state.active().unwrap();
    let other = fixture.project.path().join("src/lib.rs");
    fs::write(&other, "pub fn ajuda() {}\n").unwrap();
    answers.lock().unwrap().insert(
        "textDocument/definition".into(),
        json!({
            "uri": crate::lsp::uri::from_path(&other),
            "range": { "start": { "line": 0, "character": 7 }, "end": { "line": 0, "character": 12 } }
        }),
    );
    key(&mut viewer, Key::Char('k'), alt());
    key(&mut viewer, Key::Function(12), Modifiers::default());
    // O cursor anda antes de as respostas chegarem.
    key(&mut viewer, Key::Right, Modifiers::default());
    until(&mut viewer, "pedidos", |_| {
        received(&log, "textDocument/definition").len() == 1
    });
    for _ in 0..20 {
        viewer.update(Event::Tick);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(viewer.hover.is_none());
    assert_eq!(viewer.app.state.active(), Some(main));
}

#[test]
fn a_query_after_save_as_reopens_the_new_path_first() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    answers
        .lock()
        .unwrap()
        .insert("textDocument/hover".into(), json!({ "contents": "main" }));
    let id = viewer.app.state.active().unwrap();
    let renamed = fixture.project.path().join("src/novo.rs");
    viewer
        .texts
        .save_as(
            &mut viewer.app.state,
            &mut viewer.store,
            id,
            renamed.clone(),
        )
        .unwrap();
    key(&mut viewer, Key::Char('k'), alt());
    until(&mut viewer, "hover", |viewer| viewer.hover.is_some());
    let order: Vec<(String, String)> = log
        .lock()
        .unwrap()
        .iter()
        .filter_map(|(method, params)| {
            let uri = params["textDocument"]["uri"].as_str()?;
            Some((method.clone(), uri.rsplit('/').next()?.to_owned()))
        })
        .collect();
    let new_open = order
        .iter()
        .position(|entry| *entry == ("textDocument/didOpen".into(), "novo.rs".into()))
        .expect("didOpen do caminho novo");
    let close = order
        .iter()
        .position(|entry| *entry == ("textDocument/didClose".into(), "main.rs".into()))
        .expect("didClose do caminho antigo");
    let hover = order
        .iter()
        .position(|entry| entry.0 == "textDocument/hover")
        .unwrap();
    assert!(close < new_open && new_open < hover, "{order:?}");
    assert_eq!(order[hover].1, "novo.rs");
}
