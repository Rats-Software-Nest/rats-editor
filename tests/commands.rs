//! Testes do registro e da execução de comandos (Frente D).

use rats_editor::{
    app::{DestructiveAction, EditorState, Lifecycle, LoadFailure, LoadState, SessionId},
    commands::{
        Argument, ArgumentKind, Category, CommandError, CommandId, CommandRegistry, Invocation,
        Outcome, Unavailable, ids,
    },
    error::StateError,
    modes::{Mode, Region},
};
use std::{collections::HashSet, error::Error, path::PathBuf};

fn running() -> (CommandRegistry, EditorState) {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Minimal);
    state.start().unwrap();
    (CommandRegistry::builtin(), state)
}

fn run(registry: &CommandRegistry, state: &mut EditorState, invocation: Invocation) -> Outcome {
    registry.execute(state, invocation).unwrap().outcome
}

fn opened(outcome: Outcome) -> rats_editor::app::DocumentId {
    match outcome {
        Outcome::Opened(id) => id,
        other => panic!("esperava abertura, recebi {other:?}"),
    }
}

#[test]
fn ids_are_unique_dotted_and_match_their_category() {
    let registry = CommandRegistry::builtin();
    let specs: Vec<_> = registry.specs().collect();
    let ids: HashSet<_> = specs.iter().map(|spec| spec.id).collect();
    assert_eq!(ids.len(), specs.len());
    for spec in &specs {
        let (prefix, action) = spec.id.as_str().split_once('.').expect("categoria.ação");
        assert!(!action.is_empty() && action == action.to_lowercase());
        let expected = match prefix {
            "app" => Category::Application,
            "document" => Category::Document,
            "navigation" => Category::Navigation,
            "mode" => Category::Mode,
            "layout" => Category::Layout,
            "dialog" => Category::Dialog,
            other => panic!("prefixo inesperado {other}"),
        };
        assert_eq!(spec.category, expected, "{}", spec.id);
    }
}

#[test]
fn every_command_has_metadata() {
    let registry = CommandRegistry::builtin();
    for spec in registry.specs() {
        assert!(!spec.name.is_empty(), "{}", spec.id);
        assert!(!spec.description.is_empty(), "{}", spec.id);
        assert!(!spec.keywords.is_empty(), "{}", spec.id);
        for argument in spec.arguments {
            assert!(!argument.name.is_empty() && !argument.description.is_empty());
        }
        assert_eq!(registry.get(spec.id), Some(spec));
    }
    assert!(
        registry
            .get(CommandId::new("document.inexistente"))
            .is_none()
    );
    assert!(registry.get(ids::QUIT).unwrap().may_confirm);
    assert!(registry.get(ids::CLOSE_DOCUMENT).unwrap().may_confirm);
    assert!(!registry.get(ids::NEW_DOCUMENT).unwrap().may_confirm);
}

#[test]
fn every_mode_has_a_shortcut_and_categories_group_commands() {
    let registry = CommandRegistry::builtin();
    for mode in Mode::ALL {
        let spec = registry.get(ids::mode(mode)).unwrap();
        assert_eq!(spec.category, Category::Mode);
        assert_eq!(spec.id.as_str(), format!("mode.{}", mode.info().id));
    }
    assert_eq!(registry.by_category(Category::Mode).count(), 9);
    assert_eq!(registry.by_category(Category::Dialog).count(), 2);
    let total: usize = [
        Category::Application,
        Category::Document,
        Category::Navigation,
        Category::Mode,
        Category::Layout,
        Category::Dialog,
    ]
    .into_iter()
    .map(|category| {
        assert!(!category.name().is_empty());
        registry.by_category(category).count()
    })
    .sum();
    assert_eq!(total, registry.specs().count());
}

#[test]
fn arguments_are_validated_before_execution() {
    let (registry, mut state) = running();
    let before = state.clone();
    for (invocation, error) in [
        (
            Invocation::new(ids::OPEN_DOCUMENT),
            CommandError::MissingArgument(ids::OPEN_DOCUMENT, "caminho"),
        ),
        (
            Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Mode(Mode::Focus)),
            CommandError::WrongArgumentKind(ids::OPEN_DOCUMENT, "caminho"),
        ),
        (
            Invocation::new(ids::NEW_DOCUMENT).with(Argument::Path("a".into())),
            CommandError::TooManyArguments(ids::NEW_DOCUMENT),
        ),
        (
            Invocation::new(ids::SWITCH_MODE),
            CommandError::MissingArgument(ids::SWITCH_MODE, "modo"),
        ),
        (
            Invocation::new(CommandId::new("x.y")),
            CommandError::UnknownCommand(CommandId::new("x.y")),
        ),
    ] {
        assert_eq!(registry.execute(&mut state, invocation), Err(error));
    }
    assert_eq!(state, before, "erros não alteram o estado");
    let spec = registry.get(ids::CLOSE_DOCUMENT).unwrap();
    assert_eq!(spec.arguments[0].kind, ArgumentKind::Document);
    assert!(!spec.arguments[0].required);
}

#[test]
fn availability_depends_on_state() {
    let (registry, mut state) = running();
    let check = |state: &EditorState, id| registry.availability(state, id).unwrap();

    assert_eq!(
        check(&state, ids::CLOSE_DOCUMENT),
        Err(Unavailable::NoDocuments)
    );
    assert_eq!(
        check(&state, ids::NEXT_DOCUMENT),
        Err(Unavailable::NoDocuments)
    );
    assert_eq!(
        check(&state, ids::RETRY_LOADING),
        Err(Unavailable::NoFailedDocument)
    );
    assert_eq!(
        check(&state, ids::DISCARD),
        Err(Unavailable::NoPendingConfirmation)
    );
    assert_eq!(
        check(&state, ids::MODE_MINIMAL),
        Err(Unavailable::AlreadyInMode)
    );
    assert_eq!(check(&state, ids::NEW_DOCUMENT), Ok(()));

    run(&registry, &mut state, Invocation::new(ids::NEW_DOCUMENT));
    assert_eq!(
        check(&state, ids::NEXT_DOCUMENT),
        Err(Unavailable::SingleDocument)
    );
    assert_eq!(check(&state, ids::CLOSE_DOCUMENT), Ok(()));
    run(&registry, &mut state, Invocation::new(ids::NEW_DOCUMENT));
    assert_eq!(check(&state, ids::NEXT_DOCUMENT), Ok(()));

    let available: HashSet<_> = registry.available(&state).map(|spec| spec.id).collect();
    assert!(available.contains(&ids::NEXT_DOCUMENT));
    assert!(!available.contains(&ids::DISCARD));
    assert!(!available.contains(&ids::MODE_MINIMAL));
    assert!(available.contains(&ids::MODE_DEV));

    assert_eq!(
        registry.execute(&mut state, Invocation::new(ids::CANCEL)),
        Err(CommandError::Unavailable(
            ids::CANCEL,
            Unavailable::NoPendingConfirmation
        ))
    );
    assert_eq!(
        registry.availability(&state, CommandId::new("x.y")),
        Err(CommandError::UnknownCommand(CommandId::new("x.y")))
    );
}

#[test]
fn nothing_is_available_after_quitting() {
    let (registry, mut state) = running();
    let executed = registry
        .execute(&mut state, Invocation::new(ids::QUIT))
        .unwrap();
    assert_eq!(executed.outcome, Outcome::Done);
    assert!(executed.history.is_some());
    assert_eq!(state.lifecycle(), Lifecycle::Closed);
    assert_eq!(registry.available(&state).count(), 0);
    assert_eq!(
        registry.execute(&mut state, Invocation::new(ids::NEW_DOCUMENT)),
        Err(CommandError::Unavailable(
            ids::NEW_DOCUMENT,
            Unavailable::Closed
        ))
    );
}

#[test]
fn navigation_cycles_through_tabs() {
    let (registry, mut state) = running();
    let a = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    let b = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("b.txt".into())),
    ));
    let c = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    assert_eq!(state.active(), Some(c));

    for expected in [a, b, c, a] {
        assert_eq!(
            run(&registry, &mut state, Invocation::new(ids::NEXT_DOCUMENT)),
            Outcome::Activated(expected)
        );
    }
    for expected in [c, b] {
        assert_eq!(
            run(
                &registry,
                &mut state,
                Invocation::new(ids::PREVIOUS_DOCUMENT)
            ),
            Outcome::Activated(expected)
        );
    }
    assert_eq!(
        run(
            &registry,
            &mut state,
            Invocation::new(ids::ACTIVATE_DOCUMENT).with(Argument::Document(a))
        ),
        Outcome::Activated(a)
    );
    assert_eq!(
        state.document(b).unwrap().path(),
        Some(PathBuf::from("b.txt").as_path())
    );
}

#[test]
fn closing_and_quitting_go_through_confirmation() {
    let (registry, mut state) = running();
    let a = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    let b = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    state.record_edit(a).unwrap();

    // Sem argumento, fecha o ativo; sem alterações, fecha direto.
    let executed = registry
        .execute(&mut state, Invocation::new(ids::CLOSE_DOCUMENT))
        .unwrap();
    assert_eq!(executed.outcome, Outcome::Done);
    assert!(state.document(b).is_none());

    let Outcome::NeedsConfirmation(ask) = run(
        &registry,
        &mut state,
        Invocation::new(ids::CLOSE_DOCUMENT).with(Argument::Document(a)),
    ) else {
        panic!("esperava confirmação");
    };
    assert_eq!(ask.action, DestructiveAction::CloseDocument(a));
    let executed = registry
        .execute(&mut state, Invocation::new(ids::CANCEL))
        .unwrap();
    assert_eq!(executed.outcome, Outcome::Cancelled);
    assert_eq!(executed.history, None, "cancelar não muda o estado");

    let Outcome::NeedsConfirmation(_) = run(&registry, &mut state, Invocation::new(ids::QUIT))
    else {
        panic!("esperava confirmação");
    };
    assert_eq!(state.lifecycle(), Lifecycle::Running);
    assert_eq!(
        run(&registry, &mut state, Invocation::new(ids::DISCARD)),
        Outcome::Done
    );
    assert_eq!(state.lifecycle(), Lifecycle::Closed);
}

#[test]
fn retry_recovers_a_failed_document() {
    let (registry, mut state) = running();
    let id = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("x.md".into())),
    ));
    state
        .finish_loading(id, Err(LoadFailure::PermissionDenied))
        .unwrap();
    assert_eq!(
        run(&registry, &mut state, Invocation::new(ids::RETRY_LOADING)),
        Outcome::Done
    );
    assert_eq!(state.document(id).unwrap().load_state(), LoadState::Loading);
}

#[test]
fn mode_commands_switch_and_report_capabilities() {
    let (registry, mut state) = running();
    let Outcome::ModeSwitched(switch) = run(&registry, &mut state, Invocation::new(ids::MODE_DEV))
    else {
        panic!("esperava troca de modo");
    };
    assert_eq!((switch.from, switch.to), (Mode::Minimal, Mode::Development));
    assert_eq!(state.mode(), Mode::Development);

    let executed = registry
        .execute(
            &mut state,
            Invocation::new(ids::SWITCH_MODE).with(Argument::Mode(Mode::Development)),
        )
        .unwrap();
    assert!(matches!(executed.outcome, Outcome::ModeSwitched(s) if !s.changed()));
    assert_eq!(
        executed.history, None,
        "trocar para o mesmo modo não entra no histórico"
    );
}

#[test]
fn layout_commands_respect_locked_regions() {
    let (registry, mut state) = running();
    run(
        &registry,
        &mut state,
        Invocation::new(ids::TOGGLE_REGION).with(Argument::Region(Region::LineNumbers)),
    );
    assert!(state.modes().is_visible(Region::LineNumbers));
    let before = state.clone();
    let error = registry
        .execute(
            &mut state,
            Invocation::new(ids::HIDE_REGION).with(Argument::Region(Region::Notices)),
        )
        .unwrap_err();
    assert_eq!(
        error,
        CommandError::State(StateError::RegionLocked(Region::Notices))
    );
    assert!(error.source().is_some());
    assert_eq!(state, before);

    let executed = registry
        .execute(&mut state, Invocation::new(ids::RESET_LAYOUT))
        .unwrap();
    assert!(executed.history.is_some());
    assert!(!state.modes().is_visible(Region::LineNumbers));
    let executed = registry
        .execute(&mut state, Invocation::new(ids::RESET_LAYOUT))
        .unwrap();
    assert_eq!(executed.history, None, "nada a restaurar");
}

#[test]
fn reversible_commands_record_an_inverse_that_restores_state() {
    let (registry, mut state) = running();
    let a = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    let _b = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));

    for invocation in [
        Invocation::new(ids::NEXT_DOCUMENT),
        Invocation::new(ids::PREVIOUS_DOCUMENT),
        Invocation::new(ids::ACTIVATE_DOCUMENT).with(Argument::Document(a)),
        Invocation::new(ids::MODE_WRITE),
        Invocation::new(ids::SWITCH_MODE).with(Argument::Mode(Mode::Debug)),
        Invocation::new(ids::SHOW_REGION).with(Argument::Region(Region::Tabs)),
        Invocation::new(ids::TOGGLE_REGION).with(Argument::Region(Region::StatusBar)),
    ] {
        let spec = *registry.get(invocation.id).unwrap();
        assert!(spec.reversible, "{}", spec.id);
        let before = state.clone();
        let executed = registry.execute(&mut state, invocation.clone()).unwrap();
        assert_ne!(state, before, "{}", spec.id);
        let entry = executed.history.expect("mudança registrada");
        assert_eq!(entry.invocation, invocation);
        let inverse = entry.inverse.expect("comando reversível");
        let undone = registry.execute(&mut state, inverse).unwrap();
        assert!(undone.history.is_some());
        assert_eq!(state, before, "o inverso de {} restaura o estado", spec.id);
    }
}

#[test]
fn irreversible_commands_record_no_inverse() {
    let (registry, mut state) = running();
    for invocation in [
        Invocation::new(ids::NEW_DOCUMENT),
        Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("a".into())),
        Invocation::new(ids::CLOSE_DOCUMENT),
    ] {
        assert!(!registry.get(invocation.id).unwrap().reversible);
        let entry = registry
            .execute(&mut state, invocation)
            .unwrap()
            .history
            .unwrap();
        assert_eq!(entry.inverse, None);
    }
}

#[test]
fn errors_explain_without_leaking_paths() {
    let (registry, mut state) = running();
    let id = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("/segredo/a.txt".into())),
    ));
    let error = registry
        .execute(
            &mut state,
            Invocation::new(ids::RETRY_LOADING).with(Argument::Document(id)),
        )
        .unwrap_err();
    assert_eq!(
        error,
        CommandError::Unavailable(ids::RETRY_LOADING, Unavailable::NoFailedDocument)
    );
    let message = error.to_string();
    assert!(message.contains("document.retry") && !message.contains("segredo"));

    state
        .finish_loading(id, Err(LoadFailure::NotFound))
        .unwrap();
    let other = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    let error = registry
        .execute(
            &mut state,
            Invocation::new(ids::RETRY_LOADING).with(Argument::Document(other)),
        )
        .unwrap_err();
    assert_eq!(
        error,
        CommandError::State(StateError::InvalidLoadTransition(other))
    );
    assert!(!error.to_string().contains("segredo"));
}

#[test]
fn retry_without_argument_finds_the_failed_document() {
    let (registry, mut state) = running();
    let failed = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::OPEN_DOCUMENT).with(Argument::Path("x.md".into())),
    ));
    state
        .finish_loading(failed, Err(LoadFailure::NotFound))
        .unwrap();
    let _active = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    assert_eq!(
        registry.availability(&state, ids::RETRY_LOADING).unwrap(),
        Ok(())
    );
    assert_eq!(
        run(&registry, &mut state, Invocation::new(ids::RETRY_LOADING)),
        Outcome::Done
    );
    assert_eq!(
        state.document(failed).unwrap().load_state(),
        LoadState::Loading
    );
}

#[test]
fn region_inverse_targets_the_adjusted_mode_after_a_switch() {
    let (registry, mut state) = running();
    run(&registry, &mut state, Invocation::new(ids::MODE_DEV));
    let before = state.modes().clone();
    let entry = registry
        .execute(
            &mut state,
            Invocation::new(ids::HIDE_REGION).with(Argument::Region(Region::Tabs)),
        )
        .unwrap()
        .history
        .unwrap();
    run(&registry, &mut state, Invocation::new(ids::MODE_WRITE));
    registry
        .execute(&mut state, entry.inverse.unwrap())
        .unwrap();
    assert_eq!(
        state.modes().visible_regions(Mode::Development),
        before.visible_regions(Mode::Development)
    );
    assert!(
        state.modes().overrides().is_empty(),
        "nenhum ajuste novo na escrita"
    );
    assert_eq!(state.mode(), Mode::Writing);
}

#[test]
fn stale_discard_drops_the_outdated_confirmation() {
    let (registry, mut state) = running();
    let a = opened(run(
        &registry,
        &mut state,
        Invocation::new(ids::NEW_DOCUMENT),
    ));
    state.record_edit(a).unwrap();
    run(&registry, &mut state, Invocation::new(ids::CLOSE_DOCUMENT));
    state.record_edit(a).unwrap();
    assert_eq!(
        registry.execute(&mut state, Invocation::new(ids::DISCARD)),
        Err(CommandError::State(StateError::StaleConfirmation))
    );
    assert!(state.pending_confirmation().is_none());
    assert!(state.document(a).is_some(), "nada foi descartado");
}
