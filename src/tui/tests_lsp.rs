//! Servidores de linguagem e diagnósticos na TUI (Frente N, parte 1).

use super::tests::{Fixture, ctrl, key, screen, typed};
use super::*;
use crate::lsp::{Launched, Launcher, protocol, servers::ServerSpec};
use rats_input::{Key, Modifiers};
use rte_core::{config::Permission, modes::Mode};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufReader, pipe},
    path::Path,
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

/// Mensagens que o servidor simulado recebeu: método e parâmetros.
pub(super) type Log = Arc<Mutex<Vec<(String, Value)>>>;

/// Servidor simulado: aceita UTF-8, publica `diagnostics` a cada abertura e
/// encerra a saída quando recebe `rte/sair`.
pub(super) struct Fake {
    pub(super) log: Log,
    pub(super) diagnostics: Value,
    /// Responde `initialize` com erro.
    pub(super) refuse: bool,
    /// Respostas fixas por método (hover, definição).
    pub(super) answers: Arc<Mutex<std::collections::HashMap<String, Value>>>,
}

impl Launcher for Fake {
    fn launch(&self, _: &ServerSpec, _: &Path, _: &Path) -> io::Result<Launched> {
        let (to_server_read, to_server_write) = pipe()?;
        let (from_server_read, mut from_server_write) = pipe()?;
        let log = self.log.clone();
        let diagnostics = self.diagnostics.clone();
        let refuse = self.refuse;
        let answers = self.answers.clone();
        thread::spawn(move || {
            let mut reader = BufReader::new(to_server_read);
            while let Ok(Some(message)) = protocol::read_message(&mut reader) {
                let (method, params, id) = match message {
                    protocol::Incoming::Request { id, method, params } => {
                        (method, params, Some(id))
                    }
                    protocol::Incoming::Notification { method, params } => (method, params, None),
                    // Só a resposta ao pedido de configuração interessa.
                    protocol::Incoming::Response { id: 9000, result } => {
                        log.lock()
                            .unwrap()
                            .push(("<configuração>".into(), result.unwrap_or(Value::Null)));
                        continue;
                    }
                    protocol::Incoming::Response { .. } => continue,
                };
                log.lock().unwrap().push((method.clone(), params.clone()));
                let reply = match method.as_str() {
                    "initialize" if refuse => Some(json!({
                        "jsonrpc": "2.0", "id": id.unwrap(),
                        "error": { "code": -32603, "message": "projeto inválido" }
                    })),
                    "initialize" => Some(protocol::response(
                        id.unwrap(),
                        json!({ "capabilities": { "positionEncoding": "utf-8", "completionProvider": { "triggerCharacters": [".", ":"] } } }),
                    )),
                    // Com itens combinados, o servidor pede a configuração
                    // depois de inicializado, como o rust-analyzer.
                    "initialized" => {
                        answers
                            .lock()
                            .unwrap()
                            .get("workspace/configuration")
                            .map(|items| {
                                protocol::request(
                                    9000,
                                    "workspace/configuration",
                                    json!({ "items": items }),
                                )
                            })
                    }
                    "textDocument/didOpen" => Some(protocol::notification(
                        "textDocument/publishDiagnostics",
                        json!({ "uri": params["textDocument"]["uri"], "diagnostics": diagnostics }),
                    )),
                    "textDocument/didChange"
                        if params["contentChanges"][0]["text"]
                            .as_str()
                            .is_some_and(|text| text.contains("sair")) =>
                    {
                        break;
                    }
                    other => answers
                        .lock()
                        .unwrap()
                        .get(other)
                        .cloned()
                        .zip(id)
                        .map(|(answer, id)| protocol::response(id, answer)),
                };
                if let Some(reply) = reply
                    && protocol::write_message(&mut from_server_write, &reply).is_err()
                {
                    break;
                }
            }
        });
        Ok(Launched {
            reader: Box::new(from_server_read),
            writer: Box::new(to_server_write),
            child: None,
        })
    }
}

fn diagnostic(line: u32, start: u32, end: u32, severity: u32, message: &str) -> Value {
    json!({
        "range": { "start": { "line": line, "character": start }, "end": { "line": line, "character": end } },
        "severity": severity, "message": message, "source": "falso"
    })
}

pub(super) fn viewer_with(
    fixture: &Fixture,
    mode: Mode,
    permission: Permission,
    diagnostics: Value,
) -> (Viewer, Log) {
    fake_viewer(fixture, mode, permission, diagnostics, false)
}

fn fake_viewer(
    fixture: &Fixture,
    mode: Mode,
    permission: Permission,
    diagnostics: Value,
    refuse: bool,
) -> (Viewer, Log) {
    let mut viewer = fixture.viewer(&fixture.project.path().join("src/main.rs"), mode);
    let log = Log::default();
    viewer.lsp.enable(
        Box::new(Fake {
            log: log.clone(),
            diagnostics,
            refuse,
            answers: Default::default(),
        }),
        permission,
    );
    viewer
        .lsp
        .set_program_finder(|_| Some(PathBuf::from("/usr/bin/rust-analyzer")));
    (viewer, log)
}

/// Dá tiques até a condição valer, por até 5 s.
pub(super) fn until(viewer: &mut Viewer, what: &str, mut condition: impl FnMut(&Viewer) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !condition(viewer) {
        assert!(Instant::now() < deadline, "esperando: {what}");
        thread::sleep(Duration::from_millis(10));
        viewer.update(Event::Tick);
    }
}

fn methods(log: &Log) -> Vec<String> {
    log.lock()
        .unwrap()
        .iter()
        .map(|(method, _)| method.clone())
        .collect()
}

pub(super) fn received(log: &Log, method: &str) -> Vec<Value> {
    log.lock()
        .unwrap()
        .iter()
        .filter(|(name, _)| name == method)
        .map(|(_, params)| params.clone())
        .collect()
}

/// Abre o pedido de autorização e escolhe "Iniciar".
pub(super) fn start(viewer: &mut Viewer) {
    viewer.update(Event::Tick);
    assert!(
        matches!(
            &viewer.dialog,
            Some(dialog::DialogState {
                kind: dialog::Modal::StartServer(_),
                selected: 1
            })
        ),
        "o pedido aparece com \"Agora não\" escolhido"
    );
    key(viewer, Key::Left, Modifiers::default());
    key(viewer, Key::Enter, Modifiers::default());
    assert!(viewer.dialog.is_none());
}

#[test]
fn asks_once_and_respects_not_now() {
    let fixture = Fixture::new();
    let (mut viewer, log) = viewer_with(&fixture, Mode::Development, Permission::Ask, json!([]));
    viewer.update(Event::Tick);
    let (lines, _) = screen(&viewer, 100, 20);
    let text = lines.join("\n");
    assert!(text.contains("Iniciar rust-analyzer"), "{text}");
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert!(viewer.dialog.is_none());
    for _ in 0..3 {
        viewer.update(Event::Tick);
    }
    assert!(viewer.dialog.is_none(), "não pergunta de novo");
    assert!(viewer.lsp.running().is_empty());
    assert!(methods(&log).is_empty());
}

#[test]
fn does_not_ask_outside_modes_with_diagnostics_or_when_denied() {
    let fixture = Fixture::new();
    let (mut viewer, _) = viewer_with(&fixture, Mode::Minimal, Permission::Ask, json!([]));
    viewer.update(Event::Tick);
    assert!(viewer.dialog.is_none());

    let (mut viewer, _) = viewer_with(&fixture, Mode::Development, Permission::Deny, json!([]));
    viewer.update(Event::Tick);
    assert!(viewer.dialog.is_none());
    let (lines, _) = screen(&viewer, 120, 20);
    assert!(
        lines.join("\n").contains("external-processes"),
        "{}",
        lines.join("\n")
    );
}

#[test]
fn shows_and_walks_published_diagnostics() {
    let fixture = Fixture::new();
    let (mut viewer, log) = viewer_with(
        &fixture,
        Mode::Development,
        Permission::Ask,
        json!([
            diagnostic(1, 4, 9, 2, "variável sem uso"),
            diagnostic(0, 3, 7, 1, "função errada"),
            diagnostic(0, 0, 2, 4, "dica que não aparece"),
        ]),
    );
    start(&mut viewer);
    until(&mut viewer, "diagnósticos", |viewer| {
        viewer.diagnostic_counts().is_some()
    });
    assert_eq!(viewer.lsp.running(), vec!["rust-analyzer"]);
    assert_eq!(
        methods(&log)[..3],
        ["initialize", "initialized", "textDocument/didOpen"]
    );
    let opened = &received(&log, "textDocument/didOpen")[0]["textDocument"];
    assert_eq!(opened["languageId"], "rust");
    assert_eq!(opened["version"], 1);
    let text = fs::read_to_string(fixture.project.path().join("src/main.rs")).unwrap();
    assert_eq!(opened["text"], text.as_str());

    let (lines, _) = screen(&viewer, 100, 12);
    let status = lines.join("\n");
    assert!(status.contains("✖ 1 ⚠ 1"), "{status}");
    // A primeira linha tem o erro sublinhado na cor de erro.
    let buffer = super::tests::screen_buffer(&viewer, 100, 12);
    let underlined = (0..100)
        .filter(|x| {
            (0..12).any(|y| {
                buffer[(*x, y)]
                    .modifier
                    .contains(ratatui::style::Modifier::UNDERLINED)
            })
        })
        .count();
    assert_eq!(underlined, 4 + 5, "o erro e o aviso sublinhados");

    key(&mut viewer, Key::Function(8), Modifiers::default());
    let id = viewer.app.state.active().unwrap();
    let selection = viewer.texts.get(id).unwrap().editor.selection();
    assert_eq!(selection.range(), 3..7, "F8 vai ao primeiro");
    let (lines, _) = screen(&viewer, 100, 12);
    assert!(
        lines.join("\n").contains("falso: função errada"),
        "{}",
        lines.join("\n")
    );
    key(&mut viewer, Key::Function(8), Modifiers::default());
    let line_start = text.find('\n').unwrap() + 1;
    let selection = viewer.texts.get(id).unwrap().editor.selection();
    assert_eq!(selection.range(), line_start + 4..line_start + 9);
    key(
        &mut viewer,
        Key::Function(8),
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    let selection = viewer.texts.get(id).unwrap().editor.selection();
    assert_eq!(selection.range(), 3..7, "Shift+F8 volta");
}

#[test]
fn syncs_edits_saves_and_closing() {
    let fixture = Fixture::new();
    let (mut viewer, log) = viewer_with(&fixture, Mode::Development, Permission::Ask, json!([]));
    start(&mut viewer);
    until(&mut viewer, "didOpen", |_| {
        !received(&log, "textDocument/didOpen").is_empty()
    });
    typed(&mut viewer, "x");
    until(&mut viewer, "didChange", |_| {
        !received(&log, "textDocument/didChange").is_empty()
    });
    let change = &received(&log, "textDocument/didChange")[0];
    assert_eq!(change["textDocument"]["version"], 2);
    assert!(
        change["contentChanges"][0]["text"]
            .as_str()
            .unwrap()
            .starts_with('x')
    );
    key(&mut viewer, Key::Char('s'), ctrl());
    until(&mut viewer, "didSave", |_| {
        !received(&log, "textDocument/didSave").is_empty()
    });
    key(&mut viewer, Key::Char('w'), ctrl());
    until(&mut viewer, "didClose", |_| {
        !received(&log, "textDocument/didClose").is_empty()
    });
    assert_eq!(received(&log, "textDocument/didChange").len(), 1);
}

#[test]
fn a_server_that_exits_clears_its_diagnostics() {
    let fixture = Fixture::new();
    let (mut viewer, _) = viewer_with(
        &fixture,
        Mode::Development,
        Permission::Ask,
        json!([diagnostic(0, 0, 2, 1, "erro")]),
    );
    start(&mut viewer);
    until(&mut viewer, "diagnósticos", |viewer| {
        viewer.diagnostic_counts().is_some()
    });
    typed(&mut viewer, "sair");
    until(&mut viewer, "encerramento", |viewer| {
        viewer.lsp.running().is_empty()
    });
    assert_eq!(viewer.diagnostic_counts(), None);
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(
        lines.join("\n").contains("rust-analyzer encerrou"),
        "{}",
        lines.join("\n")
    );
}

#[test]
fn a_server_that_refuses_to_initialize_is_stopped_and_reported() {
    let fixture = Fixture::new();
    let (mut viewer, log) = fake_viewer(
        &fixture,
        Mode::Development,
        Permission::Ask,
        json!([]),
        true,
    );
    start(&mut viewer);
    until(&mut viewer, "recusa", |viewer| {
        viewer.lsp.running().is_empty()
    });
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(
        lines
            .join("\n")
            .contains("rust-analyzer recusou a inicialização"),
        "{}",
        lines.join("\n")
    );
    for _ in 0..3 {
        viewer.update(Event::Tick);
    }
    assert!(viewer.dialog.is_none(), "não pergunta de novo");
    assert_eq!(methods(&log), ["initialize"]);
}

#[test]
fn files_outside_the_project_are_not_sent() {
    let fixture = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("fora.rs");
    fs::write(&path, "fn segredo() {}\n").unwrap();
    let (mut viewer, log) = viewer_with(&fixture, Mode::Development, Permission::Ask, json!([]));
    start(&mut viewer);
    until(&mut viewer, "didOpen", |_| {
        !received(&log, "textDocument/didOpen").is_empty()
    });
    viewer.open_file(path).unwrap();
    for _ in 0..5 {
        viewer.update(Event::Tick);
        thread::sleep(Duration::from_millis(10));
    }
    let opened = received(&log, "textDocument/didOpen");
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(
        opened[0]["textDocument"]["uri"]
            .as_str()
            .unwrap()
            .ends_with("src/main.rs")
    );
}

#[test]
fn a_file_outside_the_project_does_not_ask() {
    let fixture = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    let path = outside.path().join("fora.rs");
    fs::write(&path, "fn segredo() {}\n").unwrap();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    viewer.lsp.enable(
        Box::new(Fake {
            log: Log::default(),
            diagnostics: json!([]),
            refuse: false,
            answers: Default::default(),
        }),
        Permission::Ask,
    );
    viewer
        .lsp
        .set_program_finder(|_| Some(PathBuf::from("/usr/bin/rust-analyzer")));
    viewer.open_file(path).unwrap();
    viewer.update(Event::Tick);
    assert!(viewer.dialog.is_none());
}

/// Servidores iniciados: nome, argumentos e programa.
type Launches = Arc<Mutex<Vec<(String, Vec<String>, PathBuf)>>>;

#[test]
fn configured_servers_get_their_options_and_settings() {
    use crate::lsp::config::LspConfig;
    let fixture = Fixture::new();
    let section: toml::Table = r#"
        [lsp.rust-analyzer]
        command = "/opt/ra/rust-analyzer"
        args = ["--log-file", "/tmp/ra.log"]
        settings = { rust-analyzer = { check = { command = "clippy" } } }
        initialization-options = { cargo = { features = "all" } }
    "#
    .parse()
    .unwrap();
    let mut config = LspConfig::default();
    config.read(
        rte_core::config::Source::User,
        &section["lsp"],
        &mut Vec::new(),
    );
    let table = config.table(&mut Vec::new());

    let mut viewer = fixture.viewer(
        &fixture.project.path().join("src/main.rs"),
        Mode::Development,
    );
    let log = Log::default();
    let answers: Arc<Mutex<std::collections::HashMap<String, Value>>> = Default::default();
    answers.lock().unwrap().insert(
        "workspace/configuration".into(),
        json!([{ "section": "rust-analyzer" }, { "section": "rust-analyzer.check" }, { "section": "gopls" }]),
    );
    let launched: Launches = Default::default();
    struct Recording {
        fake: Fake,
        launched: Launches,
    }
    impl Launcher for Recording {
        fn launch(&self, spec: &ServerSpec, program: &Path, root: &Path) -> io::Result<Launched> {
            self.launched.lock().unwrap().push((
                spec.name.clone(),
                spec.args.clone(),
                program.to_path_buf(),
            ));
            self.fake.launch(spec, program, root)
        }
    }
    viewer.lsp.set_servers(table);
    viewer.lsp.enable(
        Box::new(Recording {
            fake: Fake {
                log: log.clone(),
                diagnostics: json!([]),
                refuse: false,
                answers,
            },
            launched: launched.clone(),
        }),
        Permission::Ask,
    );
    viewer.lsp.set_program_finder(|program| {
        assert_eq!(program, "/opt/ra/rust-analyzer");
        Some(PathBuf::from(program))
    });
    start(&mut viewer);
    until(&mut viewer, "resposta de configuração", |_| {
        !received(&log, "<configuração>").is_empty()
    });
    assert_eq!(
        launched.lock().unwrap().as_slice(),
        [(
            "rust-analyzer".to_owned(),
            vec!["--log-file".to_owned(), "/tmp/ra.log".to_owned()],
            PathBuf::from("/opt/ra/rust-analyzer"),
        )]
    );
    assert_eq!(
        received(&log, "initialize")[0]["initializationOptions"],
        json!({ "cargo": { "features": "all" } })
    );
    assert_eq!(
        received(&log, "workspace/didChangeConfiguration"),
        [json!({ "settings": { "rust-analyzer": { "check": { "command": "clippy" } } } })]
    );
    assert_eq!(
        received(&log, "<configuração>")[0],
        json!([{ "check": { "command": "clippy" } }, { "command": "clippy" }, null])
    );
}

#[test]
fn a_disabled_server_is_never_asked_for() {
    use crate::platform::startup;
    use rte_core::cli::LaunchOptions;
    let fixture = Fixture::new();
    fs::create_dir_all(fixture.project.path().join(".rats")).unwrap();
    fs::write(
        fixture.project.path().join(".rats/editor.toml"),
        "[lsp.rust-analyzer]\nenabled = false\n",
    )
    .unwrap();
    let options = LaunchOptions {
        path: Some(fixture.project.path().join("src/main.rs")),
        ..LaunchOptions::default()
    };
    let root = startup::workspace_for(&options);
    let loaded =
        crate::platform::settings_files::load_settings(&fixture.dirs, root.as_deref(), &options);
    assert_eq!(loaded.file_issues, []);
    let (mut viewer, _) = viewer_with(&fixture, Mode::Development, Permission::Ask, json!([]));
    viewer.lsp.set_servers(loaded.lsp_servers);
    viewer.update(Event::Tick);
    assert!(viewer.dialog.is_none());
}

#[test]
fn servers_without_configuration_get_nulls() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(
        &fixture.project.path().join("src/main.rs"),
        Mode::Development,
    );
    let log = Log::default();
    let answers: Arc<Mutex<std::collections::HashMap<String, Value>>> = Default::default();
    answers.lock().unwrap().insert(
        "workspace/configuration".into(),
        json!([{ "section": "rust-analyzer" }, {}]),
    );
    viewer.lsp.enable(
        Box::new(Fake {
            log: log.clone(),
            diagnostics: json!([]),
            refuse: false,
            answers,
        }),
        Permission::Ask,
    );
    viewer
        .lsp
        .set_program_finder(|_| Some(PathBuf::from("/usr/bin/rust-analyzer")));
    start(&mut viewer);
    until(&mut viewer, "resposta de configuração", |_| {
        !received(&log, "<configuração>").is_empty()
    });
    assert_eq!(received(&log, "<configuração>")[0], json!([null, null]));
    assert!(received(&log, "workspace/didChangeConfiguration").is_empty());
    assert!(
        received(&log, "initialize")[0]
            .get("initializationOptions")
            .is_none()
    );
}
