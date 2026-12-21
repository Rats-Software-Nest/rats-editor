//! Testes das transições do estado central (Frente B).

use rats_editor::{
    app::{
        Application, Decision, DestructiveAction, DocumentId, EditorState, IDENTITY, Lifecycle,
        LoadFailure, LoadState, Request, SessionId, SessionSnapshot,
    },
    cli::LaunchOptions,
    config::{LoggingPolicy, Preferences},
    error::{InitializationError, StateError},
    frontend::Presentation,
    modes::Mode,
};
use std::{io, path::PathBuf};

fn running() -> EditorState {
    let mut state = EditorState::new(SessionId::from_raw(7), Mode::Writing);
    state.start().unwrap();
    state
}

fn ready(state: &mut EditorState, path: &str) -> DocumentId {
    let id = state.open_path(path).unwrap();
    state.finish_loading(id, Ok(())).unwrap();
    id
}

fn confirmation(request: Request) -> rats_editor::app::Confirmation {
    match request {
        Request::NeedsConfirmation(confirmation) => confirmation,
        other => panic!("esperava confirmação, recebi {other:?}"),
    }
}

#[test]
fn identity_matches_manifest_and_executable() {
    assert_eq!(IDENTITY.name, "rats-editor");
    assert_eq!(IDENTITY.executable, "rte");
    assert_eq!(IDENTITY.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(IDENTITY.directory, "rats-editor");
}

#[test]
fn lifecycle_moves_forward_only() {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Minimal);
    assert_eq!(state.lifecycle(), Lifecycle::Starting);
    assert_eq!(state.session(), SessionId::from_raw(1));
    state.start().unwrap();
    assert_eq!(state.lifecycle(), Lifecycle::Running);
    assert_eq!(state.start(), Err(StateError::AlreadyRunning));
    assert_eq!(state.abort_startup(), Err(StateError::AlreadyRunning));

    assert_eq!(state.request_quit(), Ok(Request::Completed));
    assert_eq!(state.lifecycle(), Lifecycle::Closed);
    assert_eq!(state.start(), Err(StateError::Closed));
    assert_eq!(state.open_untitled(), Err(StateError::Closed));
    assert_eq!(state.request_quit(), Err(StateError::Closed));
}

#[test]
fn startup_failure_closes_without_confirmation() {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Minimal);
    let id = state.open_untitled().unwrap();
    state.record_edit(id).unwrap();
    state.abort_startup().unwrap();
    assert_eq!(state.lifecycle(), Lifecycle::Closed);
    assert!(state.documents().is_empty());
}

#[test]
fn application_closes_state_when_frontend_is_unavailable() {
    let logging = LoggingPolicy::resolve(Some(&std::env::temp_dir()), None).unwrap();
    let mut app = Application::with_session(
        LaunchOptions {
            mode: Some(Mode::Review),
            ..LaunchOptions::default()
        },
        Preferences::default(),
        logging,
        SessionId::from_raw(3),
    );
    assert_eq!(app.state.lifecycle(), Lifecycle::Starting);
    assert_eq!(app.state.mode(), Mode::Review);
    assert_eq!(app.state.session(), SessionId::from_raw(3));
    assert_eq!(
        app.start(),
        Err(InitializationError::FrontendUnavailable(Presentation::Tui))
    );
    assert_eq!(app.state.lifecycle(), Lifecycle::Closed);
}

#[test]
fn document_ids_are_unique_and_never_reused() {
    let mut state = running();
    let first = state.open_untitled().unwrap();
    let second = state.open_path("a.txt").unwrap();
    assert!(second > first);
    assert_eq!(state.request_close(second), Ok(Request::Completed));
    let third = state.open_untitled().unwrap();
    assert!(third > second);
    assert_eq!(
        state.documents().iter().map(|d| d.id()).collect::<Vec<_>>(),
        [first, third]
    );
}

#[test]
fn opening_activates_and_closing_picks_a_neighbour() {
    let mut state = running();
    assert_eq!(state.active(), None);
    let a = state.open_untitled().unwrap();
    let b = state.open_untitled().unwrap();
    let c = state.open_untitled().unwrap();
    assert_eq!(state.active(), Some(c));

    state.activate(b).unwrap();
    assert_eq!(state.active_document().map(|d| d.id()), Some(b));
    state.request_close(b).unwrap();
    assert_eq!(state.active(), Some(c), "o seguinte assume");
    state.request_close(c).unwrap();
    assert_eq!(state.active(), Some(a), "sem seguinte, o anterior assume");
    state.request_close(a).unwrap();
    assert_eq!(state.active(), None);

    let d = state.open_untitled().unwrap();
    let e = state.open_untitled().unwrap();
    state.request_close(d).unwrap();
    assert_eq!(state.active(), Some(e), "fechar outro preserva o ativo");
}

#[test]
fn unknown_documents_are_rejected_without_changes() {
    let mut state = running();
    let id = state.open_untitled().unwrap();
    state.request_close(id).unwrap();
    let before = state.clone();
    assert_eq!(state.activate(id), Err(StateError::UnknownDocument(id)));
    assert_eq!(state.record_edit(id), Err(StateError::UnknownDocument(id)));
    assert_eq!(
        state.request_close(id),
        Err(StateError::UnknownDocument(id))
    );
    assert_eq!(state, before);
}

#[test]
fn loading_failure_and_recovery() {
    let mut state = running();
    let id = state.open_path("relatorio.md").unwrap();
    assert_eq!(state.document(id).unwrap().load_state(), LoadState::Loading);
    assert_eq!(state.record_edit(id), Err(StateError::DocumentNotReady(id)));
    assert_eq!(
        state.retry_loading(id),
        Err(StateError::InvalidLoadTransition(id))
    );

    let failure = LoadFailure::from_io(io::ErrorKind::PermissionDenied);
    state.finish_loading(id, Err(failure)).unwrap();
    assert_eq!(
        state.document(id).unwrap().load_state(),
        LoadState::Failed(LoadFailure::PermissionDenied)
    );
    assert_eq!(
        state.finish_loading(id, Ok(())),
        Err(StateError::InvalidLoadTransition(id))
    );
    assert_eq!(
        state.mark_saved(id, 0),
        Err(StateError::DocumentNotReady(id))
    );

    state.retry_loading(id).unwrap();
    state.finish_loading(id, Ok(())).unwrap();
    assert!(state.document(id).unwrap().is_ready());
    assert_eq!(
        state.retry_loading(id),
        Err(StateError::InvalidLoadTransition(id))
    );
    assert_eq!(state.record_edit(id), Ok(1));
}

#[test]
fn load_failures_do_not_carry_paths() {
    for (kind, failure) in [
        (io::ErrorKind::NotFound, LoadFailure::NotFound),
        (
            io::ErrorKind::PermissionDenied,
            LoadFailure::PermissionDenied,
        ),
        (io::ErrorKind::InvalidData, LoadFailure::InvalidData),
        (io::ErrorKind::Interrupted, LoadFailure::Other),
    ] {
        assert_eq!(LoadFailure::from_io(kind), failure);
        assert!(!failure.to_string().contains('/'));
    }
}

#[test]
fn unsaved_changes_follow_revisions() {
    let mut state = running();
    let id = state.open_untitled().unwrap();
    let other = ready(&mut state, "b.txt");
    assert!(state.unsaved().is_empty());

    assert_eq!(state.record_edit(id), Ok(1));
    assert_eq!(state.record_edit(id), Ok(2));
    assert_eq!(state.unsaved(), [id]);

    // Salvamento da revisão 2 iniciado; nova edição chega antes da confirmação.
    assert_eq!(state.record_edit(id), Ok(3));
    state.mark_saved(id, 2).unwrap();
    assert!(state.document(id).unwrap().is_modified());
    state.mark_saved(id, 3).unwrap();
    assert!(!state.document(id).unwrap().is_modified());

    // Uma confirmação atrasada não reabre alterações já salvas.
    state.mark_saved(id, 1).unwrap();
    assert_eq!(state.document(id).unwrap().saved_revision(), 3);
    assert_eq!(state.mark_saved(id, 4), Err(StateError::FutureRevision(id)));
    assert!(state.unsaved().is_empty());

    state.record_edit(other).unwrap();
    state.record_edit(id).unwrap();
    assert_eq!(state.unsaved(), [id, other]);
}

#[test]
fn closing_a_modified_document_needs_confirmation() {
    let mut state = running();
    let id = state.open_untitled().unwrap();
    state.record_edit(id).unwrap();

    let ask = confirmation(state.request_close(id).unwrap());
    assert_eq!(ask.action, DestructiveAction::CloseDocument(id));
    assert_eq!(ask.affected, [id]);
    assert_eq!(state.pending_confirmation(), Some(&ask));
    assert_eq!(state.documents().len(), 1);

    assert_eq!(
        state.confirm(ask.token, Decision::Cancel),
        Ok(Request::Cancelled)
    );
    assert_eq!(state.pending_confirmation(), None);
    assert_eq!(state.documents().len(), 1);
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Err(StateError::NoPendingConfirmation)
    );

    let ask = confirmation(state.request_close(id).unwrap());
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Ok(Request::Completed)
    );
    assert!(state.documents().is_empty());
}

#[test]
fn quit_lists_every_unsaved_document() {
    let mut state = running();
    let a = state.open_untitled().unwrap();
    let _clean = state.open_untitled().unwrap();
    let c = ready(&mut state, "c.txt");
    state.record_edit(c).unwrap();
    state.record_edit(a).unwrap();

    let ask = confirmation(state.request_quit().unwrap());
    assert_eq!(ask.action, DestructiveAction::Quit);
    assert_eq!(ask.affected, [a, c]);
    assert_eq!(state.lifecycle(), Lifecycle::Running);
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Ok(Request::Completed)
    );
    assert_eq!(state.lifecycle(), Lifecycle::Closed);
    assert!(state.documents().is_empty());
}

#[test]
fn confirmation_becomes_stale_when_documents_change() {
    let mut state = running();
    let a = state.open_untitled().unwrap();
    let b = state.open_untitled().unwrap();
    state.record_edit(a).unwrap();

    // Nova edição depois do pedido: o diálogo mostrava outra situação.
    let ask = confirmation(state.request_quit().unwrap());
    state.record_edit(a).unwrap();
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Err(StateError::StaleConfirmation)
    );
    assert_eq!(state.lifecycle(), Lifecycle::Running);
    assert_eq!(state.pending_confirmation(), None);

    // Outro documento passou a ter alterações.
    let ask = confirmation(state.request_quit().unwrap());
    state.record_edit(b).unwrap();
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Err(StateError::StaleConfirmation)
    );

    // Salvo enquanto o diálogo estava aberto: pedir de novo fecha sem perguntar.
    let ask = confirmation(state.request_close(a).unwrap());
    let revision = state.document(a).unwrap().revision();
    state.mark_saved(a, revision).unwrap();
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Err(StateError::StaleConfirmation)
    );
    assert_eq!(state.request_close(a), Ok(Request::Completed));
}

#[test]
fn a_new_request_replaces_the_pending_one() {
    let mut state = running();
    let a = state.open_untitled().unwrap();
    state.record_edit(a).unwrap();
    let first = confirmation(state.request_close(a).unwrap());
    let second = confirmation(state.request_quit().unwrap());
    assert_ne!(first.token, second.token);
    assert_eq!(
        state.confirm(first.token, Decision::Discard),
        Err(StateError::NoPendingConfirmation)
    );
    assert_eq!(state.pending_confirmation(), Some(&second));
    assert_eq!(
        state.confirm(second.token, Decision::Discard),
        Ok(Request::Completed)
    );
}

#[test]
fn snapshot_keeps_only_persistent_state() {
    let mut state = running();
    let _untitled = state.open_untitled().unwrap();
    let a = ready(&mut state, "a.txt");
    let b = state.open_path("b.txt").unwrap();
    state.finish_loading(b, Err(LoadFailure::NotFound)).unwrap();
    state.record_edit(a).unwrap();
    state.activate(a).unwrap();

    let snapshot = state.snapshot();
    assert_eq!(
        snapshot,
        SessionSnapshot {
            mode: Some(Mode::Writing),
            documents: vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")],
            active: Some(0),
            layouts: Vec::new(),
            pinned: Vec::new(),
        }
    );

    state.activate(state.documents()[0].id()).unwrap();
    assert_eq!(state.snapshot().active, None, "sem nome não é persistido");
}

#[test]
fn restore_starts_a_fresh_session_from_a_snapshot() {
    let snapshot = SessionSnapshot {
        mode: Some(Mode::Development),
        documents: vec![PathBuf::from("a.rs"), PathBuf::from("b.rs")],
        active: Some(1),
        layouts: Vec::new(),
        pinned: Vec::new(),
    };
    let state = EditorState::restore(SessionId::from_raw(9), None, snapshot.clone());
    assert_eq!(state.lifecycle(), Lifecycle::Starting);
    assert_eq!(state.mode(), Mode::Development);
    assert_eq!(state.documents().len(), 2);
    assert!(
        state
            .documents()
            .iter()
            .all(|d| d.load_state() == LoadState::Loading && !d.is_modified())
    );
    assert_eq!(
        state.active_document().and_then(|d| d.path()),
        Some(PathBuf::from("b.rs").as_path())
    );
    assert_eq!(
        state.snapshot(),
        snapshot,
        "ida e volta preservam o snapshot"
    );

    let explicit = EditorState::restore(
        SessionId::from_raw(9),
        Some(Mode::Focus),
        SessionSnapshot {
            active: Some(5),
            ..snapshot
        },
    );
    assert_eq!(explicit.mode(), Mode::Focus, "o lançamento tem precedência");
    assert_eq!(explicit.active(), None, "índice inválido é ignorado");
    assert_eq!(
        EditorState::restore(SessionId::from_raw(1), None, SessionSnapshot::default()).mode(),
        Mode::Minimal
    );
}

#[cfg(unix)]
#[test]
fn non_utf8_paths_survive_state_and_snapshot() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};

    let path = PathBuf::from(OsString::from_vec(b"notas-\xff.md".to_vec()));
    let mut state = running();
    let id = state.open_path(path.clone()).unwrap();
    assert_eq!(state.document(id).unwrap().path(), Some(path.as_path()));
    assert_eq!(state.snapshot().documents, [path]);
}

#[test]
fn state_errors_do_not_mention_paths() {
    let mut state = running();
    let id = state.open_path("/segredo/arquivo.txt").unwrap();
    let error = state.record_edit(id).unwrap_err();
    assert!(!error.to_string().contains("segredo"));
    assert!(error.to_string().contains(&id.get().to_string()));
}
