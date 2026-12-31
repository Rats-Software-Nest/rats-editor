//! Renomear e símbolos na paleta (Frente N, parte 4).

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

fn range(line: u32, start: u32, end: u32) -> Value {
    json!({ "start": { "line": line, "character": start }, "end": { "line": line, "character": end } })
}

fn uri(path: &std::path::Path) -> String {
    crate::lsp::uri::from_path(path)
}

#[test]
fn renames_in_the_open_document_and_in_a_closed_file() {
    let fixture = Fixture::new();
    let other = fixture.project.path().join("src/util.rs");
    fs::write(&other, "pub fn main_util() { main(); }\n").unwrap();
    let (mut viewer, log, answers) = ready(&fixture);
    let main = fixture.project.path().join("src/main.rs");
    answers.lock().unwrap().insert(
        "textDocument/rename".into(),
        json!({ "changes": {
            uri(&main): [{ "range": range(0, 3, 7), "newText": "inicio" }],
            uri(&other): [{ "range": range(0, 21, 25), "newText": "inicio" }]
        } }),
    );
    // Cursor em "main" (linha 0, coluna 4).
    for _ in 0..4 {
        key(&mut viewer, Key::Right, Modifiers::default());
    }
    key(&mut viewer, Key::Function(2), Modifiers::default());
    let (lines, _) = screen(&viewer, 80, 16);
    let all = lines.join("\n");
    assert!(
        all.contains("Renomear símbolo") && all.contains("main"),
        "{all}"
    );
    // Apaga "main" e digita o novo nome.
    for _ in 0..4 {
        key(&mut viewer, Key::Backspace, Modifiers::default());
    }
    type_text(&mut viewer, "inicio");
    key(&mut viewer, Key::Enter, Modifiers::default());
    until(&mut viewer, "renomear", |viewer| {
        viewer
            .message
            .as_deref()
            .is_some_and(|m| m.starts_with("Renomeado"))
    });
    let asked = &received(&log, "textDocument/rename")[0];
    assert_eq!(asked["newName"], "inicio");
    assert_eq!(asked["position"], json!({ "line": 0, "character": 4 }));
    assert_eq!(
        viewer.message.as_deref(),
        Some("Renomeado: 2 trocas em 2 arquivos. Salve para gravar.")
    );
    // O documento de origem continua ativo, com o cursor no nome novo.
    assert!(text_of(&viewer).starts_with("fn inicio() {"));
    let id = viewer.app.state.active().unwrap();
    assert_eq!(viewer.texts.get(id).unwrap().editor.selection().head, 9);
    // O outro arquivo foi aberto e trocado, mas não gravado.
    let other_id = viewer.app.state.find_path(&other).unwrap();
    assert_eq!(
        viewer.texts.get(other_id).unwrap().editor.text(),
        "pub fn main_util() { inicio(); }\n"
    );
    assert_eq!(
        fs::read_to_string(&other).unwrap(),
        "pub fn main_util() { main(); }\n"
    );
    // Um Ctrl+Z desfaz a troca no documento ativo.
    key(&mut viewer, Key::Char('z'), ctrl());
    assert!(text_of(&viewer).starts_with("fn main() {"));
}

#[test]
fn refuses_renames_outside_the_project_or_with_file_operations() {
    let fixture = Fixture::new();
    let (mut viewer, _log, answers) = ready(&fixture);
    answers.lock().unwrap().insert(
        "textDocument/rename".into(),
        json!({ "changes": { "file:///etc/hosts": [{ "range": range(0, 0, 1), "newText": "x" }] } }),
    );
    key(&mut viewer, Key::Function(2), Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    until(&mut viewer, "recusa", |viewer| viewer.message.is_some());
    assert_eq!(
        viewer.message.as_deref(),
        Some("O renomear mexeria em arquivos fora do projeto; nada foi trocado.")
    );
    assert!(text_of(&viewer).starts_with("fn main() {"));
    answers.lock().unwrap().insert(
        "textDocument/rename".into(),
        json!({ "documentChanges": [{ "kind": "create", "uri": "file:///x.rs" }] }),
    );
    key(&mut viewer, Key::Function(2), Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    until(&mut viewer, "recusa", |viewer| {
        viewer
            .message
            .as_deref()
            .is_some_and(|m| m.contains("criar"))
    });
    // Nome vazio fica no diálogo, com erro.
    key(&mut viewer, Key::Function(2), Modifiers::default());
    for _ in 0..4 {
        key(&mut viewer, Key::Backspace, Modifiers::default());
    }
    key(&mut viewer, Key::Enter, Modifiers::default());
    let (lines, _) = screen(&viewer, 80, 16);
    assert!(lines.join("\n").contains("Digite o novo nome."));
}

#[test]
fn palette_lists_document_and_project_symbols() {
    let fixture = Fixture::new();
    let (mut viewer, log, answers) = ready(&fixture);
    let main = fixture.project.path().join("src/main.rs");
    let other = fixture.project.path().join("src/util.rs");
    fs::write(&other, "pub struct Ajuda;\n").unwrap();
    answers.lock().unwrap().insert(
        "textDocument/documentSymbol".into(),
        json!([{ "name": "main", "kind": 12, "range": range(0, 0, 11), "selectionRange": range(0, 3, 7) }]),
    );
    answers.lock().unwrap().insert(
        "workspace/symbol".into(),
        json!([{ "name": "Ajuda", "kind": 23, "location": { "uri": uri(&other), "range": range(0, 11, 16) } }]),
    );
    key(&mut viewer, Key::Char('p'), ctrl());
    type_text(&mut viewer, "@");
    until(&mut viewer, "símbolos", |viewer| {
        !viewer.symbols.symbols.is_empty()
    });
    let asked = &received(&log, "textDocument/documentSymbol")[0];
    assert_eq!(asked["textDocument"]["uri"], uri(&main));
    let (lines, _) = screen(&viewer, 90, 16);
    let all = lines.join("\n");
    assert!(
        all.contains("main") && all.contains("fn · src/main.rs:1"),
        "{all}"
    );
    key(&mut viewer, Key::Enter, Modifiers::default());
    let id = viewer.app.state.active().unwrap();
    assert_eq!(
        viewer.texts.get(id).unwrap().editor.selection().range(),
        3..7
    );
    // `#` pede ao servidor com a consulta.
    key(&mut viewer, Key::Char('p'), ctrl());
    type_text(&mut viewer, "#aju");
    until(&mut viewer, "projeto", |viewer| {
        viewer.symbols.symbols.iter().any(|s| s.name == "Ajuda")
    });
    let queries: Vec<String> = received(&log, "workspace/symbol")
        .iter()
        .map(|params| params["query"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(queries.last().map(String::as_str), Some("aju"));
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(
        viewer.app.state.active(),
        viewer.app.state.find_path(&other)
    );
    // Alt+B volta ao documento de antes.
    key(
        &mut viewer,
        Key::Char('b'),
        Modifiers {
            alt: true,
            ..Modifiers::default()
        },
    );
    assert_eq!(viewer.app.state.active(), viewer.app.state.find_path(&main));
}
