//! Testes da Frente E com documentos simulados em `MemoryStore`.

use rats_editor::{
    app::{
        Confirmation, Decision, DestructiveAction, DocumentId, EditorState, ExternalChange,
        ExternalResolution, LoadFailure, LoadOutcome, LoadState, RECENT_LIMIT, Request,
        SaveFailure, SaveOutcome, SessionId, SessionSnapshot, SortKey,
        path::{normalize, tab_titles},
        store::{DocumentStore, Expectation, MemoryStore, StoreError},
    },
    commands::{Argument, CommandRegistry, Invocation, Outcome, Unavailable, ids},
    error::StateError,
    modes::Mode,
};
use std::path::{Path, PathBuf};

fn running() -> EditorState {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Development);
    state.start().unwrap();
    state
}

fn loaded(state: &mut EditorState, store: &mut MemoryStore, path: &str) -> DocumentId {
    let id = state.open_path(path).unwrap();
    assert!(matches!(
        state.load(store, id).unwrap(),
        LoadOutcome::Loaded(_)
    ));
    id
}

fn ask(request: Request) -> Confirmation {
    match request {
        Request::NeedsConfirmation(confirmation) => confirmation,
        other => panic!("esperava confirmação, recebi {other:?}"),
    }
}

#[test]
fn paths_are_normalized_lexically() {
    for (input, expected) in [
        ("/a/./b/../c.rs", "/a/c.rs"),
        ("/../a", "/a"),
        ("a/b/../../c", "c"),
        ("../x", "../x"),
        ("./", "."),
        ("a//b", "a/b"),
    ] {
        assert_eq!(
            normalize(Path::new(input)),
            PathBuf::from(expected),
            "{input}"
        );
    }
}

#[test]
fn duplicate_paths_activate_the_open_document() {
    let mut state = running();
    let a = state.open_path("/p/src/main.rs").unwrap();
    let b = state.open_path("/p/README.md").unwrap();
    assert_eq!(state.active(), Some(b));
    assert_eq!(state.open_path("/p/src/../src/./main.rs").unwrap(), a);
    assert_eq!(state.active(), Some(a));
    assert_eq!(state.documents().len(), 2);
    assert_eq!(state.find_path(Path::new("/p/README.md")), Some(b));
    assert_eq!(state.find_path(Path::new("/p/outro.md")), None);
    assert_eq!(
        state.document(a).unwrap().path(),
        Some(Path::new("/p/src/main.rs")),
        "o caminho original é preservado"
    );
}

#[test]
fn untitled_documents_are_numbered_without_reuse() {
    let mut state = running();
    let one = state.open_untitled().unwrap();
    let two = state.open_untitled().unwrap();
    assert_eq!(state.document(one).unwrap().display_name(), "Sem nome 1");
    assert_eq!(state.document(two).unwrap().untitled_number(), Some(2));
    state.request_close(one).unwrap();
    let three = state.open_untitled().unwrap();
    assert_eq!(state.document(three).unwrap().display_name(), "Sem nome 3");
    assert_eq!(state.document(three).unwrap().key(), None);
}

#[test]
fn loading_records_metadata_from_the_store() {
    let mut store = MemoryStore::new();
    let stamp = store.put("/p/a.txt", "olá");
    store.put("/p/ro.txt", "x");
    store.set_read_only(Path::new("/p/ro.txt"), true);
    let mut state = running();

    let id = state.open_path("/p/a.txt").unwrap();
    assert_eq!(
        state.load(&mut store, id),
        Ok(LoadOutcome::Loaded("olá".into()))
    );
    let document = state.document(id).unwrap();
    assert_eq!(document.load_state(), LoadState::Ready);
    assert_eq!(document.stamp(), Some(stamp));
    assert_eq!(document.size(), Some(4));
    assert_eq!(document.display_name(), "a.txt");
    assert!(!document.is_read_only());
    assert_eq!(
        state.load(&mut store, id),
        Err(StateError::InvalidLoadTransition(id))
    );

    let ro = loaded(&mut state, &mut store, "/p/ro.txt");
    assert!(state.document(ro).unwrap().is_read_only());
    state.record_edit(ro).unwrap();
    assert_eq!(
        state.save(&mut store, ro, b"y", 1),
        Err(StateError::ReadOnly(ro))
    );
}

#[test]
fn load_failures_can_be_retried() {
    let mut store = MemoryStore::new();
    store.deny("/p/secreto.txt");
    let mut state = running();
    let missing = state.open_path("/p/ausente.txt").unwrap();
    assert_eq!(
        state.load(&mut store, missing),
        Ok(LoadOutcome::Failed(LoadFailure::NotFound))
    );
    let denied = state.open_path("/p/secreto.txt").unwrap();
    assert_eq!(
        state.load(&mut store, denied),
        Ok(LoadOutcome::Failed(LoadFailure::PermissionDenied))
    );

    store.put("/p/ausente.txt", "agora existe");
    state.retry_loading(missing).unwrap();
    assert!(matches!(
        state.load(&mut store, missing),
        Ok(LoadOutcome::Loaded(_))
    ));

    let untitled = state.open_untitled().unwrap();
    assert_eq!(
        state.load(&mut store, untitled),
        Err(StateError::InvalidLoadTransition(untitled))
    );
}

#[test]
fn saving_writes_and_marks_the_revision_saved() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "v1");
    let mut state = running();
    let id = loaded(&mut state, &mut store, "/p/a.txt");
    state.record_edit(id).unwrap();
    let revision = state.record_edit(id).unwrap();

    let SaveOutcome::Saved(stamp) = state.save(&mut store, id, b"v2", revision).unwrap() else {
        panic!("esperava salvar");
    };
    assert_eq!(store.content(Path::new("/p/a.txt")), Some(&b"v2"[..]));
    let document = state.document(id).unwrap();
    assert!(!document.is_modified());
    assert_eq!(document.stamp(), Some(stamp));
    assert_eq!(
        state.save(&mut store, id, b"v3", revision + 1),
        Err(StateError::FutureRevision(id))
    );
}

#[test]
fn untitled_documents_need_save_as() {
    let mut store = MemoryStore::new();
    let mut state = running();
    let id = state.open_untitled().unwrap();
    let revision = state.record_edit(id).unwrap();
    assert_eq!(
        state.save(&mut store, id, b"x", revision),
        Err(StateError::Untitled(id))
    );

    let other = loaded_with(&mut state, &mut store, "/p/ocupado.txt");
    assert_eq!(
        state.save_as(&mut store, id, "/p/./ocupado.txt", b"x", revision),
        Err(StateError::AlreadyOpen(other))
    );

    assert!(matches!(
        state.save_as(&mut store, id, "/p/novo.txt", b"x", revision),
        Ok(SaveOutcome::Saved(_))
    ));
    let document = state.document(id).unwrap();
    assert_eq!(document.path(), Some(Path::new("/p/novo.txt")));
    assert_eq!(document.untitled_number(), None);
    assert!(!document.is_modified());
    assert_eq!(state.find_path(Path::new("/p/novo.txt")), Some(id));
}

fn loaded_with(state: &mut EditorState, store: &mut MemoryStore, path: &str) -> DocumentId {
    store.put(path, "");
    loaded(state, store, path)
}

#[test]
fn save_failures_leave_the_document_unchanged() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "v1");
    let mut state = running();
    let id = loaded(&mut state, &mut store, "/p/a.txt");
    let revision = state.record_edit(id).unwrap();
    store.deny("/p/a.txt");
    let before = state.clone();
    assert_eq!(
        state.save(&mut store, id, b"v2", revision),
        Ok(SaveOutcome::Failed(SaveFailure::PermissionDenied))
    );
    assert_eq!(state, before);
}

#[test]
fn external_modification_blocks_saving_until_resolved() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "v1");
    let mut state = running();
    let id = loaded(&mut state, &mut store, "/p/a.txt");
    let revision = state.record_edit(id).unwrap();

    let external = store.put("/p/a.txt", "outro programa");
    assert_eq!(
        state.save(&mut store, id, b"meu", revision),
        Ok(SaveOutcome::Conflict(ExternalChange::Modified(external)))
    );
    assert_eq!(
        store.content(Path::new("/p/a.txt")),
        Some(&b"outro programa"[..])
    );
    assert!(state.document(id).unwrap().is_modified());

    assert_eq!(
        state.resolve_external(id, ExternalResolution::KeepMine),
        Ok(Request::Completed)
    );
    assert_eq!(state.document(id).unwrap().external_change(), None);
    let revision = state.document(id).unwrap().revision();
    assert!(matches!(
        state.save(&mut store, id, b"meu", revision),
        Ok(SaveOutcome::Saved(_))
    ));
    assert_eq!(store.content(Path::new("/p/a.txt")), Some(&b"meu"[..]));
}

#[test]
fn check_external_detects_changes_and_deletions() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "a");
    store.put("/p/b.txt", "b");
    let mut state = running();
    let a = loaded(&mut state, &mut store, "/p/a.txt");
    let b = loaded(&mut state, &mut store, "/p/b.txt");
    let _untitled = state.open_untitled().unwrap();
    let _pending = state.open_path("/p/c.txt").unwrap();

    assert_eq!(state.check_external(&mut store), Ok(vec![]));
    let stamp = store.put("/p/a.txt", "a2");
    store.remove(Path::new("/p/b.txt"));
    assert_eq!(
        state.check_external(&mut store),
        Ok(vec![
            (a, Some(ExternalChange::Modified(stamp))),
            (b, Some(ExternalChange::Deleted)),
        ])
    );
    assert_eq!(
        state.check_external(&mut store),
        Ok(vec![]),
        "sem repetir avisos"
    );
    assert!(
        state
            .tabs()
            .iter()
            .any(|tab| tab.id == b && tab.external.is_some())
    );

    // Arquivo apagado: manter o conteúdo recria o arquivo no próximo salvamento.
    state
        .resolve_external(b, ExternalResolution::KeepMine)
        .unwrap();
    assert!(
        state.document(b).unwrap().is_modified(),
        "o disco difere do editor"
    );
    let revision = state.document(b).unwrap().revision();
    assert!(matches!(
        state.save(&mut store, b, b"b", revision),
        Ok(SaveOutcome::Saved(_))
    ));
    assert_eq!(
        state.resolve_external(b, ExternalResolution::Reload),
        Err(StateError::NoExternalChange(b))
    );
}

#[test]
fn reload_discards_changes_only_after_confirmation() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "v1");
    let mut state = running();
    let id = loaded(&mut state, &mut store, "/p/a.txt");

    // Sem alterações locais, recarrega direto.
    store.put("/p/a.txt", "v2");
    state.check_external(&mut store).unwrap();
    assert_eq!(
        state.resolve_external(id, ExternalResolution::Reload),
        Ok(Request::Completed)
    );
    assert_eq!(
        state.load(&mut store, id),
        Ok(LoadOutcome::Loaded("v2".into()))
    );

    // Com alterações locais, pede confirmação.
    state.record_edit(id).unwrap();
    store.put("/p/a.txt", "v3");
    state.check_external(&mut store).unwrap();
    let confirmation = ask(state
        .resolve_external(id, ExternalResolution::Reload)
        .unwrap());
    assert_eq!(confirmation.action, DestructiveAction::Reload(id));
    assert_eq!(
        state.confirm(confirmation.token, Decision::Discard),
        Ok(Request::Completed)
    );
    let document = state.document(id).unwrap();
    assert_eq!(document.load_state(), LoadState::Loading);
    assert!(!document.is_modified());
    assert_eq!(
        state.load(&mut store, id),
        Ok(LoadOutcome::Loaded("v3".into()))
    );
}

#[test]
fn recent_paths_are_unique_most_recent_first_and_capped() {
    let mut state = running();
    state.open_path("/p/a").unwrap();
    state.open_path("/p/b").unwrap();
    state.open_untitled().unwrap();
    state.open_path("/p/./a").unwrap();
    assert_eq!(
        state.recent(),
        [PathBuf::from("/p/./a"), PathBuf::from("/p/b")]
    );

    for index in 0..RECENT_LIMIT + 5 {
        state.open_path(format!("/q/{index}")).unwrap();
    }
    assert_eq!(state.recent().len(), RECENT_LIMIT);
    assert_eq!(
        state.recent()[0],
        PathBuf::from(format!("/q/{}", RECENT_LIMIT + 4))
    );
}

#[test]
fn activation_order_tracks_recent_use() {
    let mut state = running();
    let a = state.open_untitled().unwrap();
    let b = state.open_untitled().unwrap();
    let c = state.open_untitled().unwrap();
    state.activate(a).unwrap();
    assert_eq!(state.recently_active(), [a, c, b]);
    state.request_close(c).unwrap();
    assert_eq!(state.recently_active(), [a, b]);
}

#[test]
fn tabs_disambiguate_homonyms() {
    let titles = tab_titles(&[
        Some(Path::new("/p/src/app/mod.rs")),
        Some(Path::new("/p/src/modes/mod.rs")),
        Some(Path::new("/p/README.md")),
        None,
        Some(Path::new("/x/a/lib.rs")),
        Some(Path::new("/y/a/lib.rs")),
    ]);
    assert_eq!(
        titles,
        [
            Some("mod.rs — app".into()),
            Some("mod.rs — modes".into()),
            Some("README.md".into()),
            None,
            Some("lib.rs — x/a".into()),
            Some("lib.rs — y/a".into()),
        ]
    );

    let mut state = running();
    state.open_path("/p/src/app/mod.rs").unwrap();
    let untitled = state.open_untitled().unwrap();
    let tabs = state.tabs();
    assert_eq!(tabs[0].title, "mod.rs");
    assert_eq!(tabs[1].title, "Sem nome 1");
    assert!(tabs[1].active && !tabs[0].active);
    assert_eq!(tabs[1].id, untitled);
}

#[test]
fn pinned_tabs_stay_first_and_moves_stay_in_group() {
    let mut state = running();
    let a = state.open_path("/p/a").unwrap();
    let b = state.open_path("/p/b").unwrap();
    let c = state.open_path("/p/c").unwrap();
    let order = |state: &EditorState| state.tabs().iter().map(|t| t.id).collect::<Vec<_>>();

    state.pin(c).unwrap();
    assert_eq!(order(&state), [c, a, b]);
    state.pin(b).unwrap();
    assert_eq!(order(&state), [c, b, a]);
    state.move_document(a, 0).unwrap();
    assert_eq!(
        order(&state),
        [c, b, a],
        "não fixado não passa à frente dos fixados"
    );
    state.move_document(b, 0).unwrap();
    assert_eq!(order(&state), [b, c, a]);
    state.unpin(b).unwrap();
    assert_eq!(order(&state), [c, b, a]);
    assert!(!state.document(b).unwrap().is_pinned());
    let gone = state.open_untitled().unwrap();
    state.request_close(gone).unwrap();
    assert_eq!(
        state.move_document(gone, 0),
        Err(StateError::UnknownDocument(gone))
    );
}

#[test]
fn sorting_respects_groups() {
    let mut state = running();
    let z = state.open_path("/p/Zeta.md").unwrap();
    let a = state.open_path("/q/alfa.md").unwrap();
    let untitled = state.open_untitled().unwrap();
    let m = state.open_path("/a/meio.md").unwrap();
    state.pin(m).unwrap();
    let order = |state: &EditorState| state.tabs().iter().map(|t| t.id).collect::<Vec<_>>();

    state.sort_documents(SortKey::Name).unwrap();
    assert_eq!(order(&state), [m, a, untitled, z]);
    state.sort_documents(SortKey::Path).unwrap();
    assert_eq!(order(&state), [m, z, a, untitled]);
    state.sort_documents(SortKey::Opened).unwrap();
    assert_eq!(order(&state), [m, z, a, untitled]);
}

#[test]
fn close_others_and_close_all_keep_pinned_tabs() {
    let mut state = running();
    let pinned = state.open_untitled().unwrap();
    state.pin(pinned).unwrap();
    let a = state.open_untitled().unwrap();
    let b = state.open_untitled().unwrap();
    let c = state.open_untitled().unwrap();
    state.record_edit(c).unwrap();
    state.record_edit(pinned).unwrap();

    let confirmation = ask(state.request_close_others(a).unwrap());
    assert_eq!(confirmation.affected, [c], "fixado não entra na lista");
    assert_eq!(
        state.confirm(confirmation.token, Decision::Discard),
        Ok(Request::Completed)
    );
    let ids: Vec<_> = state.documents().iter().map(|d| d.id()).collect();
    assert_eq!(ids, [pinned, a]);
    assert!(state.document(b).is_none());

    assert_eq!(state.request_close_all(), Ok(Request::Completed));
    let ids: Vec<_> = state.documents().iter().map(|d| d.id()).collect();
    assert_eq!(ids, [pinned]);
}

#[test]
fn snapshot_restores_pinned_tabs_and_ignores_duplicates() {
    let mut state = running();
    let a = state.open_path("/p/a").unwrap();
    let _b = state.open_path("/p/b").unwrap();
    state.pin(a).unwrap();
    let snapshot = state.snapshot();
    assert_eq!(snapshot.pinned, [0]);

    let restored = EditorState::restore(SessionId::from_raw(2), None, snapshot.clone());
    assert!(restored.documents()[0].is_pinned());
    assert_eq!(restored.snapshot(), snapshot);

    let duplicated = SessionSnapshot {
        documents: vec!["/p/a".into(), "/p/./a".into()],
        pinned: vec![7],
        ..SessionSnapshot::default()
    };
    let restored = EditorState::restore(SessionId::from_raw(3), None, duplicated);
    assert_eq!(restored.documents().len(), 1);
}

#[test]
fn memory_store_honours_expectations() {
    let mut store = MemoryStore::new();
    let path = Path::new("/p/a");
    assert_eq!(store.stamp(path), Ok(None));
    let first = store.write(path, b"1", Expectation::Absent).unwrap();
    assert_eq!(
        store.write(path, b"2", Expectation::Absent),
        Err(StoreError::Conflict(Some(first)))
    );
    let second = store
        .write(path, b"2", Expectation::Unchanged(first))
        .unwrap();
    assert_ne!(first, second);
    assert_eq!(
        store.write(path, b"3", Expectation::Unchanged(first)),
        Err(StoreError::Conflict(Some(second)))
    );
    assert!(store.write(path, b"3", Expectation::Any).is_ok());
    assert_eq!(store.read(Path::new("/nada")), Err(StoreError::NotFound));
}

#[test]
fn document_commands_cover_tabs_and_external_changes() {
    let registry = CommandRegistry::builtin();
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "a");
    let mut state = running();
    let a = loaded(&mut state, &mut store, "/p/a.txt");
    let b = state.open_untitled().unwrap();

    let executed = registry
        .execute(
            &mut state,
            Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("/p/./a.txt".into())),
        )
        .unwrap();
    assert_eq!(executed.outcome, Outcome::Activated(a));
    assert_eq!(state.documents().len(), 2);

    assert_eq!(
        registry.availability(&state, ids::RELOAD_EXTERNAL).unwrap(),
        Err(Unavailable::NoExternalChange)
    );
    store.put("/p/a.txt", "a2");
    state.check_external(&mut store).unwrap();
    state.activate(b).unwrap();
    let executed = registry
        .execute(&mut state, Invocation::new(ids::RELOAD_EXTERNAL))
        .unwrap();
    assert_eq!(
        executed.outcome,
        Outcome::Done,
        "mira o documento com mudança"
    );
    assert_eq!(state.document(a).unwrap().load_state(), LoadState::Loading);

    registry
        .execute(&mut state, Invocation::new(ids::PIN_DOCUMENT))
        .unwrap();
    assert!(state.document(b).unwrap().is_pinned());
    registry
        .execute(&mut state, Invocation::new(ids::CLOSE_ALL))
        .unwrap();
    assert_eq!(state.documents().len(), 1);
    registry
        .execute(&mut state, Invocation::new(ids::UNPIN_DOCUMENT))
        .unwrap();
    registry
        .execute(&mut state, Invocation::new(ids::CLOSE_OTHERS))
        .unwrap();
    assert_eq!(
        state.documents().len(),
        1,
        "o alvo de fechar os outros fica"
    );
}

#[test]
fn keeping_a_deleted_file_is_not_reported_again() {
    let mut store = MemoryStore::new();
    store.put("/p/b.txt", "b");
    let mut state = running();
    let b = loaded(&mut state, &mut store, "/p/b.txt");
    store.remove(Path::new("/p/b.txt"));
    state.check_external(&mut store).unwrap();
    state
        .resolve_external(b, ExternalResolution::KeepMine)
        .unwrap();
    assert_eq!(state.check_external(&mut store), Ok(vec![]));

    // Se o arquivo voltar, é uma mudança nova.
    let stamp = store.put("/p/b.txt", "de volta");
    assert_eq!(
        state.check_external(&mut store),
        Ok(vec![(b, Some(ExternalChange::Modified(stamp)))])
    );
}

#[test]
fn a_deleted_file_cannot_be_reloaded() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "a");
    let mut state = running();
    let a = loaded(&mut state, &mut store, "/p/a.txt");
    state.record_edit(a).unwrap();
    store.remove(Path::new("/p/a.txt"));
    state.check_external(&mut store).unwrap();
    let before = state.clone();
    assert_eq!(
        state.resolve_external(a, ExternalResolution::Reload),
        Err(StateError::FileDeleted(a))
    );
    assert_eq!(state, before, "as alterações continuam");
}

#[test]
fn reload_confirmation_is_stale_once_the_change_is_gone() {
    let mut store = MemoryStore::new();
    let original = store.put("/p/a.txt", "a");
    let mut state = running();
    let a = loaded(&mut state, &mut store, "/p/a.txt");
    state.record_edit(a).unwrap();
    store.put("/p/a.txt", "b");
    state.check_external(&mut store).unwrap();
    let confirmation = ask(state
        .resolve_external(a, ExternalResolution::Reload)
        .unwrap());

    // O usuário escolhe manter por outro caminho antes de responder; o pedido
    // de recarga pendente fica obsoleto.
    let _ = original;
    state
        .resolve_external(a, ExternalResolution::KeepMine)
        .unwrap();
    assert_eq!(
        state.confirm(confirmation.token, Decision::Discard),
        Err(StateError::StaleConfirmation)
    );
    assert!(
        state.document(a).unwrap().is_modified(),
        "nada foi descartado"
    );
}

#[test]
fn closing_the_active_document_updates_activation_order() {
    let mut state = running();
    let a = state.open_untitled().unwrap();
    let b = state.open_untitled().unwrap();
    let _c = state.open_untitled().unwrap();
    let d = state.open_untitled().unwrap();
    state.activate(a).unwrap();
    state.request_close(a).unwrap();
    assert_eq!(state.active(), Some(b));
    assert_eq!(state.recently_active()[0], b);
    assert_eq!(state.recently_active()[1], d);
}

#[test]
fn tab_titles_use_normalized_paths() {
    let mut state = running();
    state.open_path("/p/x/../a/mod.rs").unwrap();
    state.open_path("/q/a/mod.rs").unwrap();
    let titles: Vec<_> = state.tabs().into_iter().map(|tab| tab.title).collect();
    assert_eq!(titles, ["mod.rs — p/a", "mod.rs — q/a"]);
}

#[test]
fn save_as_to_its_own_path_still_detects_conflicts() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "v1");
    let mut state = running();
    let a = loaded(&mut state, &mut store, "/p/a.txt");
    let revision = state.record_edit(a).unwrap();
    let external = store.put("/p/a.txt", "outro");
    assert_eq!(
        state.save_as(&mut store, a, "/p/./a.txt", b"meu", revision),
        Ok(SaveOutcome::Conflict(ExternalChange::Modified(external)))
    );
    assert_eq!(store.content(Path::new("/p/a.txt")), Some(&b"outro"[..]));
}

#[test]
fn documents_loaded_outside_the_store_are_not_flagged() {
    let mut store = MemoryStore::new();
    store.put("/p/a.txt", "a");
    let mut state = running();
    let a = state.open_path("/p/a.txt").unwrap();
    state.finish_loading(a, Ok(())).unwrap();
    assert!(!state.document(a).unwrap().is_tracked());
    assert_eq!(state.check_external(&mut store), Ok(vec![]));
    let revision = state.record_edit(a).unwrap();
    assert!(matches!(
        state.save(&mut store, a, b"novo", revision),
        Ok(SaveOutcome::Saved(_))
    ));
    assert!(state.document(a).unwrap().is_tracked());
}
