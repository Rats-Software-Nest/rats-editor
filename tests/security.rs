//! Testes de segurança e qualidade (Frente H).

use rats_editor::{
    app::{
        Decision, DestructiveAction, DocumentId, EditorState, Request, SessionId, store::StoreError,
    },
    commands::{CommandRegistry, ids},
    config::{LogLevel, LoggingPolicy, LoggingSettings, Permission, SecuritySettings},
    diagnostics::{
        Diagnostic, DiagnosticLog, Field, LogContract, MAX_FIELDS, MAX_TEXT, MemorySink, REDACTED,
        Redactor, includes,
    },
    error::{
        ArgumentError, AuthorizationError, ConfigurationError, ErrorCode, PathError, SettingError,
        StateError, UiError,
    },
    modes::{Mode, Region},
    security::{
        AccessConcern, AccessDecision, AccessDenial, AccessPolicy, Authorization, Authorizer,
        ExternalOperation, FileFacts, OperationKind, paths,
    },
    ui::PanelId,
};
use std::{
    collections::HashSet,
    error::Error,
    path::{Path, PathBuf},
    time::Duration,
};

fn running() -> EditorState {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Development);
    state.start().unwrap();
    state
}

fn ready(state: &mut EditorState, path: &str) -> DocumentId {
    let id = state.open_path(path).unwrap();
    state.finish_loading(id, Ok(())).unwrap();
    id
}

fn some_id() -> DocumentId {
    running().open_untitled().unwrap()
}

// --- H.01 Erros ---

fn sample_errors() -> Vec<Box<dyn ErrorAndCode>> {
    let doc = some_id();
    vec![
        Box::new(ArgumentError::UnknownOption { position: 2 }),
        Box::new(ArgumentError::ExtraPath),
        Box::new(ConfigurationError::StateDirectoryUnavailable),
        Box::new(ConfigurationError::LogDirectoryNotAbsolute),
        Box::new(StateError::Closed),
        Box::new(StateError::UnknownDocument(doc)),
        Box::new(StateError::StaleConfirmation),
        Box::new(StateError::RegionLocked(Region::Notices)),
        Box::new(StateError::FileDeleted(doc)),
        Box::new(SettingError::UnknownKey),
        Box::new(SettingError::OutOfRange { min: 1, max: 2 }),
        Box::new(UiError::PanelHidden(PanelId::Terminal)),
        Box::new(UiError::LastGroup),
        Box::new(StoreError::NotFound),
        Box::new(StoreError::Conflict(None)),
        Box::new(PathError::ContainsNul),
        Box::new(AuthorizationError::UnknownRequest),
    ]
}

trait ErrorAndCode: Error + ErrorCode + Send + Sync + 'static {}
impl<T: Error + ErrorCode + Send + Sync + 'static> ErrorAndCode for T {}

#[test]
fn errors_have_stable_codes_and_messages() {
    let errors = sample_errors();
    let codes: HashSet<_> = errors.iter().map(|e| e.code()).collect();
    assert_eq!(codes.len(), errors.len());
    for error in &errors {
        let code = error.code();
        let (area, reason) = code.split_once('.').expect(code);
        assert!(!area.is_empty() && !reason.is_empty(), "{code}");
        assert!(
            code.chars()
                .all(|c| c.is_ascii_lowercase() || c == '.' || c == '-'),
            "{code}"
        );
        assert!(!error.to_string().is_empty(), "{code}");
    }
}

#[test]
fn wrapped_errors_keep_the_inner_code() {
    use rats_editor::{commands::CommandError, error::InitializationError};
    assert_eq!(UiError::State(StateError::Closed).code(), "state.closed");
    assert_eq!(
        CommandError::State(StateError::Closed).code(),
        "state.closed"
    );
    assert_eq!(
        InitializationError::State(StateError::AlreadyRunning).code(),
        "state.already-running"
    );
}

// --- H.02, H.07 Diagnósticos e dados sensíveis ---

#[test]
fn paths_are_redacted_unless_allowed() {
    let home = PathBuf::from("/home/ana");
    let diagnostic = Diagnostic::new(LogLevel::Warn, "document.load-failed", "falhou")
        .with("path", Field::Path(home.join("segredo.txt")))
        .with("token", Field::Sensitive)
        .with("attempt", Field::Integer(2));

    let hidden = Redactor::new(false, Some(&home)).render(&diagnostic);
    assert_eq!(hidden.fields[0], ("path", REDACTED.to_owned()));
    assert_eq!(hidden.fields[1], ("token", REDACTED.to_owned()));
    assert_eq!(hidden.fields[2], ("attempt", "2".to_owned()));

    let shown = Redactor::new(true, Some(&home)).render(&diagnostic);
    assert_eq!(shown.fields[0].1, "~/segredo.txt");
    assert_eq!(shown.fields[1].1, REDACTED);
}

#[test]
fn records_escape_control_characters_and_respect_limits() {
    let mut diagnostic = Diagnostic::new(LogLevel::Info, "test.event", "linha\nforjada\u{1b}[31m");
    for _ in 0..MAX_FIELDS + 3 {
        diagnostic = diagnostic.with("x", Field::Text("a".repeat(MAX_TEXT + 10)));
    }
    let record = Redactor::new(false, None).render(&diagnostic);
    assert_eq!(record.message, "linha\\u{a}forjada\\u{1b}[31m");
    assert_eq!(record.fields.len(), MAX_FIELDS + 1);
    assert_eq!(
        record.fields[MAX_FIELDS],
        ("omitted_fields", "3".to_owned())
    );
    assert_eq!(record.fields[0].1.chars().count(), MAX_TEXT + 1);
}

#[test]
fn diagnostics_from_errors_never_carry_paths() {
    let error = StateError::FileDeleted(some_id());
    let diagnostic = Diagnostic::from_error(LogLevel::Error, &error);
    assert_eq!(diagnostic.event, "state.file-deleted");
    assert!(!diagnostic.message.contains('/'));
}

#[test]
fn log_filters_by_level() {
    let policy = LoggingPolicy::configure(
        &LoggingSettings {
            level: LogLevel::Warn,
            directory: Some(PathBuf::from("/var/log/rte")),
            ..LoggingSettings::default()
        },
        Default::default(),
    )
    .unwrap();
    let mut log = DiagnosticLog::new(&policy, None, MemorySink::default());
    assert!(log.emit(&Diagnostic::new(LogLevel::Error, "a.b", "erro")));
    assert!(log.emit(&Diagnostic::new(LogLevel::Warn, "a.b", "aviso")));
    assert!(!log.emit(&Diagnostic::new(LogLevel::Info, "a.b", "info")));
    assert_eq!(log.sink().records.len(), 2);
    assert!(includes(LogLevel::Trace, LogLevel::Error));
    assert!(!includes(LogLevel::Error, LogLevel::Warn));
}

// --- H.09 Contrato com o rats-logging ---

#[test]
fn log_contract_maps_policy_to_rats_logging() {
    let settings = LoggingSettings {
        level: LogLevel::Debug,
        directory: Some(PathBuf::from("/var/log/rte")),
        retention_days: 7,
        max_file_mib: 2,
        record_paths: false,
    };
    let policy = LoggingPolicy::configure(&settings, Default::default()).unwrap();
    let contract = LogContract::new(&policy, SessionId::from_raw(42));
    assert_eq!(contract.application, "rats-editor");
    assert_eq!(contract.session_id, SessionId::from_raw(42).to_string());
    assert_eq!(contract.level, LogLevel::Debug);
    assert_eq!(contract.file, Path::new("/var/log/rte/rte.log"));
    assert_eq!(contract.max_bytes, 2 * 1024 * 1024);
    assert_eq!(contract.retain_age, Duration::from_secs(7 * 86_400));
    assert!(contract.daily);
    assert!(contract.redact_fields.contains(&"path"));

    let open = LoggingPolicy::configure(
        &LoggingSettings {
            record_paths: true,
            ..settings
        },
        Default::default(),
    )
    .unwrap();
    assert!(
        LogContract::new(&open, SessionId::from_raw(1))
            .redact_fields
            .is_empty()
    );
}

// --- H.05, H.06 Caminhos ---

#[test]
fn path_validation() {
    assert_eq!(paths::validate(Path::new("/p/a.rs")), Ok(()));
    assert_eq!(paths::validate(Path::new("a.rs")), Err(PathError::Relative));
    assert_eq!(
        paths::validate(Path::new("/p/a\0b")),
        Err(PathError::ContainsNul)
    );
    let long_name = format!("/p/{}", "n".repeat(256));
    assert_eq!(
        paths::validate(Path::new(&long_name)),
        Err(PathError::ComponentTooLong)
    );
    let long_path = format!("/{}", ["d"; 2100].join("/"));
    assert_eq!(
        paths::validate(Path::new(&long_path)),
        Err(PathError::TooLong)
    );
}

#[test]
fn display_escapes_control_and_backslash() {
    assert_eq!(paths::display(Path::new("/p/a b.rs")), "/p/a b.rs");
    assert_eq!(paths::display(Path::new("/p/a\nb")), "/p/a\\u{a}b");
    assert_eq!(paths::display(Path::new("/p/a\\b")), "/p/a\\\\b");
}

#[cfg(unix)]
#[test]
fn non_utf8_paths_survive_the_whole_flow() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let raw = OsStr::from_bytes(b"/p/rel\xF3rio.md");
    let path = Path::new(raw);
    assert_eq!(paths::display(path), "/p/rel\\xf3rio.md");
    assert_eq!(paths::validate(path), Ok(()));

    let mut state = running();
    let id = state.open_path(path).unwrap();
    state.finish_loading(id, Ok(())).unwrap();
    assert_eq!(state.document(id).unwrap().path(), Some(path));
    assert_eq!(state.document(id).unwrap().display_name(), "rel\\xf3rio.md");
    assert_eq!(state.tabs()[0].title, "rel\\xf3rio.md");
    assert_eq!(state.find_path(path), Some(id));

    let snapshot = state.snapshot();
    assert_eq!(snapshot.documents, [path.to_path_buf()]);
}

// --- H.03 Acesso a arquivos ---

fn policy(follow: bool) -> AccessPolicy {
    let settings = SecuritySettings {
        follow_external_symlinks: follow,
        large_file_limit_mib: 1,
        ..SecuritySettings::default()
    };
    AccessPolicy::new(&settings, Some(Path::new("/p")))
}

fn facts(size: u64, target: Option<&str>) -> FileFacts {
    FileFacts {
        size,
        symlink_target: target.map(PathBuf::from),
    }
}

#[test]
fn access_policy_decisions() {
    let strict = policy(false);
    let path = Path::new("/p/src/a.rs");
    assert_eq!(
        strict.check_open(path, &facts(10, None)),
        AccessDecision::Allow
    );
    assert_eq!(
        strict.check_open(path, &facts(2 * 1024 * 1024, None)),
        AccessDecision::Confirm(AccessConcern::LargeFile {
            size: 2 * 1024 * 1024,
            limit: 1024 * 1024
        })
    );
    assert_eq!(
        strict.check_open(path, &facts(10, Some("/etc/shadow"))),
        AccessDecision::Deny(AccessDenial::ExternalSymlink)
    );
    // `..` não engana a comparação com a raiz.
    assert_eq!(
        strict.check_open(path, &facts(10, Some("/p/../etc/x"))),
        AccessDecision::Deny(AccessDenial::ExternalSymlink)
    );
    assert_eq!(
        strict.check_open(path, &facts(10, Some("/p/outro.rs"))),
        AccessDecision::Allow
    );
    // Abrir um arquivo de fora, sem link, continua permitido.
    assert_eq!(
        strict.check_open(Path::new("/etc/hosts"), &facts(10, None)),
        AccessDecision::Allow
    );
    assert_eq!(
        strict.check_open(Path::new("rel.rs"), &facts(10, None)),
        AccessDecision::Deny(AccessDenial::InvalidPath(PathError::Relative))
    );
    assert_eq!(
        policy(true).check_open(path, &facts(10, Some("/etc/x"))),
        AccessDecision::Allow
    );
    assert_eq!(
        strict.check_save(path, Some(Path::new("/tmp/x"))),
        AccessDecision::Deny(AccessDenial::ExternalSymlink)
    );
    assert_eq!(strict.check_save(path, None), AccessDecision::Allow);
    assert!(strict.inside_workspace(Path::new("/p/./a")));
    assert!(!strict.inside_workspace(Path::new("/pq/a")));
}

// --- H.04 Confirmação destrutiva ---

#[test]
fn every_destructive_action_asks_before_losing_work() {
    let actions: Vec<fn(&mut EditorState, DocumentId) -> Request> = vec![
        |s, id| s.request_close(id).unwrap(),
        |s, _| s.request_close_all().unwrap(),
        |s, _| s.request_quit().unwrap(),
    ];
    for action in actions {
        let mut state = running();
        let id = ready(&mut state, "/p/a.rs");
        state.record_edit(id).unwrap();
        let Request::NeedsConfirmation(confirmation) = action(&mut state, id) else {
            panic!("esperava confirmação");
        };
        assert_eq!(confirmation.affected, [id]);
        state.confirm(confirmation.token, Decision::Cancel).unwrap();
        assert!(state.document(id).unwrap().is_modified());
    }

    let mut state = running();
    let keep = ready(&mut state, "/p/a.rs");
    let other = ready(&mut state, "/p/b.rs");
    state.record_edit(other).unwrap();
    let Request::NeedsConfirmation(confirmation) = state.request_close_others(keep).unwrap() else {
        panic!("esperava confirmação");
    };
    assert_eq!(confirmation.action, DestructiveAction::CloseOthers(keep));
}

#[test]
fn stale_confirmations_never_discard_newer_work() {
    let mut state = running();
    let id = ready(&mut state, "/p/a.rs");
    state.record_edit(id).unwrap();
    let Request::NeedsConfirmation(confirmation) = state.request_close(id).unwrap() else {
        panic!("esperava confirmação");
    };
    state.record_edit(id).unwrap();
    assert_eq!(
        state.confirm(confirmation.token, Decision::Discard),
        Err(StateError::StaleConfirmation)
    );
    assert!(state.document(id).is_some());
}

#[test]
fn only_commands_that_can_lose_work_declare_confirmation() {
    let registry = CommandRegistry::builtin();
    let expected: HashSet<_> = [
        ids::QUIT,
        ids::CLOSE_DOCUMENT,
        ids::CLOSE_OTHERS,
        ids::CLOSE_ALL,
        ids::RELOAD_EXTERNAL,
    ]
    .into_iter()
    .collect();
    let declared: HashSet<_> = registry
        .specs()
        .filter(|spec| spec.may_confirm)
        .map(|spec| spec.id)
        .collect();
    assert_eq!(declared, expected);
}

// --- H.08 Autorização de operações externas ---

fn process(target: &str) -> ExternalOperation {
    ExternalOperation {
        kind: OperationKind::Process,
        target: target.to_owned(),
        purpose: "formatar ao salvar".to_owned(),
    }
}

#[test]
fn external_operations_need_one_grant_each() {
    let mut authorizer = Authorizer::new(Permission::Ask);
    let Authorization::Pending(first) = authorizer.request(process("rustfmt")) else {
        panic!("esperava pedido");
    };
    let Authorization::Pending(second) = authorizer.request(process("rustfmt")) else {
        panic!("esperava pedido");
    };
    assert_ne!(first, second);
    assert_eq!(authorizer.pending().count(), 2);

    let grant = authorizer.grant(first).unwrap();
    assert_eq!(grant.operation().target, "rustfmt");
    assert_eq!(
        authorizer.grant(first).unwrap_err(),
        AuthorizationError::UnknownRequest
    );
    assert_eq!(grant.consume().purpose, "formatar ao salvar");

    authorizer.deny(second).unwrap();
    assert_eq!(
        authorizer.deny(second),
        Err(AuthorizationError::UnknownRequest)
    );
    assert_eq!(authorizer.pending().count(), 0);
}

#[test]
fn denied_processes_never_become_pending() {
    let mut authorizer = Authorizer::new(Permission::Deny);
    assert_eq!(authorizer.request(process("make")), Authorization::Denied);
    assert_eq!(authorizer.pending().count(), 0);
    let network = ExternalOperation {
        kind: OperationKind::Network,
        target: "api.exemplo".to_owned(),
        purpose: "assistente".to_owned(),
    };
    assert!(matches!(
        authorizer.request(network),
        Authorization::Pending(_)
    ));
    authorizer.cancel_all();
    assert_eq!(authorizer.pending().count(), 0);
}
