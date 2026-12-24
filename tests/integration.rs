//! Integração de ponta a ponta das frentes A a H (H.10, H.11).
//!
//! Os cenários percorrem o caminho real de uso: argumentos do CLI,
//! configuração em camadas, aplicação, documentos num armazenamento simulado,
//! comandos, interface lógica, políticas de segurança e diagnósticos.

use rats_editor::{
    app::{Application, Decision, LoadFailure, LoadOutcome, SessionId, store::MemoryStore},
    cli::{self, Action},
    commands::{CommandRegistry, Invocation, Outcome},
    config::{
        Environment, Layer, LogLevel, LoggingPolicy, Permission, Source, Value, layout_key, resolve,
    },
    diagnostics::{Diagnostic, DiagnosticLog, Field, MemorySink, REDACTED},
    modes::{Mode, Region},
    security::{
        AccessDecision, AccessPolicy, Authorization, Authorizer, ExternalOperation, FileFacts,
        OperationKind, WorkspaceRoot,
    },
    ui::{DialogKind, Focus, Interface, Level, PaletteAction, Part, Response},
};
use std::{ffi::OsString, path::Path};

fn launch(args: &[&str]) -> cli::LaunchOptions {
    match cli::parse(args.iter().map(OsString::from)).unwrap() {
        Action::Launch(options) => options,
        other => panic!("esperava lançamento, recebi {other:?}"),
    }
}

#[test]
fn edit_and_close_flow_from_cli_to_interface() {
    // CLI e configuração: o usuário prefere o modo escrita, o CLI pede dev.
    let options = launch(&["--dev", "/p/main.rs"]);
    let user = Layer::new(Source::User)
        .with("startup.mode", Value::Text("write".into()))
        .with(
            layout_key(Mode::Development, Region::BottomPanel),
            Value::Bool(false),
        );
    let workspace = Layer::new(Source::Workspace)
        .with("security.external-processes", Value::Text("deny".into()));
    let resolution = resolve([user, workspace, Layer::from_launch(&options)]);
    assert_eq!(resolution.issues.len(), 1, "workspace não altera segurança");

    let home = Path::new("/home/ana");
    let logging = LoggingPolicy::configure(
        &resolution.settings.logging,
        Environment {
            state_home: None,
            home: Some(home),
        },
    )
    .unwrap();
    let mut app = Application::configured(
        options,
        resolution.settings.clone(),
        logging.clone(),
        SessionId::from_raw(9),
    );
    assert_eq!(app.state.mode(), Mode::Development);
    assert!(!app.state.modes().is_visible(Region::BottomPanel));

    // Interface recebe os avisos da configuração.
    let mut ui = Interface::new();
    ui.notify_settings_issues(&resolution.issues);
    assert_eq!(ui.notifications().count(Level::Warning), 1);

    // Abrir o arquivo do CLI, conferindo a política de acesso primeiro.
    let target = app.workspace.target.clone().unwrap();
    let root = WorkspaceRoot {
        path: "/p".into(),
        resolved: "/p".into(),
    };
    let access = AccessPolicy::new(&app.settings.security, Some(&root));
    let facts = FileFacts {
        size: 12,
        resolved: target.clone(),
    };
    assert_eq!(access.check_open(&target, &facts), AccessDecision::Allow);
    let mut store = MemoryStore::new();
    store.put(&target, "fn main() {}");
    app.state.start().unwrap();
    let id = app.state.open_path(&target).unwrap();
    assert!(matches!(
        app.state.load(&mut store, id).unwrap(),
        LoadOutcome::Loaded(_)
    ));
    app.state.record_edit(id).unwrap();
    ui.observe(&app.state);
    assert!(ui.take_changes().contains(Part::Tabs));
    let status = ui.status(&app.state, &app.preferences);
    assert!(status.iter().any(|item| item.text == "main.rs ●"));

    // Fechar pela paleta pede confirmação, que vira o diálogo da frente.
    let registry = CommandRegistry::builtin();
    ui.open_palette(">fechar documento");
    let Some(PaletteAction::Command(command)) = ui.palette().unwrap().accept(&app.state, &registry)
    else {
        panic!("esperava um comando");
    };
    ui.close_palette();
    let executed = registry
        .execute(&mut app.state, Invocation::new(command))
        .unwrap();
    let Outcome::NeedsConfirmation(confirmation) = executed.outcome else {
        panic!("esperava confirmação, recebi {:?}", executed.outcome);
    };
    ui.observe(&app.state);
    assert_eq!(ui.focus(&app.state), Focus::Dialog);
    let dialog = ui.dialog(&app.state).unwrap();
    assert!(matches!(dialog.kind, DialogKind::Confirmation(_)));
    assert_eq!(
        dialog.buttons[dialog.default_button].response,
        Response::Decision(Decision::Cancel)
    );

    // O usuário cancela: nada se perde.
    app.state
        .confirm(confirmation.token, Decision::Cancel)
        .unwrap();
    ui.observe(&app.state);
    assert!(ui.dialog(&app.state).is_none());
    assert!(app.state.document(id).unwrap().is_modified());

    // Processos externos seguem a configuração do usuário (o workspace foi
    // ignorado), então formatar pede autorização.
    let mut authorizer = Authorizer::new(app.settings.security.external_processes);
    assert_eq!(app.settings.security.external_processes, Permission::Ask);
    let request = authorizer.request(ExternalOperation {
        kind: OperationKind::Process,
        target: "rustfmt".into(),
        purpose: "formatar ao salvar".into(),
    });
    assert!(matches!(request, Authorization::Pending(_)));
}

#[test]
fn failures_are_logged_without_paths() {
    let options = launch(&["/home/ana/segredo/notas.md"]);
    let resolution = resolve([Layer::from_launch(&options)]);
    let logging = LoggingPolicy::configure(
        &resolution.settings.logging,
        Environment {
            state_home: Some(Path::new("/tmp/estado")),
            home: None,
        },
    )
    .unwrap();
    assert_eq!(logging.level, LogLevel::Info);
    let mut app = Application::configured(
        options,
        resolution.settings,
        logging.clone(),
        SessionId::from_raw(3),
    );
    app.state.start().unwrap();
    let target = app.workspace.target.clone().unwrap();
    let id = app.state.open_path(&target).unwrap();

    // O arquivo não existe no armazenamento simulado.
    let mut store = MemoryStore::new();
    let outcome = app.state.load(&mut store, id).unwrap();
    assert_eq!(outcome, LoadOutcome::Failed(LoadFailure::NotFound));

    let mut log = DiagnosticLog::new(
        &logging,
        Some(Path::new("/home/ana")),
        MemorySink::default(),
    );
    let diagnostic = Diagnostic::new(LogLevel::Warn, "document.load-failed", "falha ao abrir")
        .with("path", Field::Path(target.clone()))
        .with("document", Field::Text(id.to_string()));
    assert!(log.emit(&diagnostic));
    let record = &log.sink().records[0];
    assert_eq!(record.fields[0], ("path", REDACTED.to_owned()));
    let all = format!("{record:?}");
    assert!(!all.contains("segredo"));

    let mut ui = Interface::new();
    ui.observe(&app.state);
    let status = ui.status(&app.state, &app.preferences);
    assert!(status.iter().any(|item| item.text == "falha ao abrir"));
}
