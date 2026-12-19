//! Testes dos modos de interface (Frente C).

use rats_editor::{
    app::{Application, Decision, EditorState, LoadFailure, Request, SessionId, SessionSnapshot},
    cli::{self, Action, LaunchOptions},
    config::{LoggingPolicy, Preferences},
    error::StateError,
    frontend::Presentation,
    keymap::Keymap,
    modes::{Capabilities, Capability, Flag, LayoutOverride, Mode, Region, Regions},
};
use std::{collections::HashSet, ffi::OsString};

fn running(mode: Mode) -> EditorState {
    let mut state = EditorState::new(SessionId::from_raw(1), mode);
    state.start().unwrap();
    state
}

#[test]
fn registry_has_eight_distinct_modes() {
    assert_eq!(Mode::ALL.len(), 8);
    for field in [
        |m: Mode| m.info().id,
        |m: Mode| m.info().name,
        |m: Mode| m.info().long_flag,
        |m: Mode| m.info().short_flag,
    ] {
        let values: HashSet<_> = Mode::ALL.into_iter().map(field).collect();
        assert_eq!(values.len(), 8);
    }
    for mode in Mode::ALL {
        assert!(!mode.info().purpose.is_empty());
    }
}

#[test]
fn aliases_and_ids_round_trip_through_the_registry() {
    for mode in Mode::ALL {
        let info = mode.info();
        assert_eq!(Mode::from_flag(info.long_flag), Some(mode));
        assert_eq!(Mode::from_flag(info.short_flag), Some(mode));
        assert_eq!(Mode::from_id(info.id), Some(mode));
        assert!(info.long_flag.starts_with("--") && info.short_flag.len() == 2);

        let Action::Launch(options) = cli::parse([OsString::from(info.short_flag)]).unwrap() else {
            panic!("esperava lançamento");
        };
        assert_eq!(options.mode, Some(mode));
        assert!(cli::HELP.contains(info.long_flag) && cli::HELP.contains(info.short_flag));
    }
    for unknown in ["", "zen", "--zen", "-z", "Minimal"] {
        assert_eq!(Mode::from_flag(unknown), None);
        assert_eq!(Mode::from_id(unknown), None);
    }
}

#[test]
fn every_mode_reaches_tools_on_demand() {
    for mode in Mode::ALL {
        let capabilities = mode.capabilities();
        assert!(
            capabilities.contains(Capability::CommandPalette),
            "{mode:?}"
        );
        assert!(capabilities.contains(Capability::Search), "{mode:?}");
    }
}

#[test]
fn capabilities_follow_each_mode_purpose() {
    use Capability::*;
    let minimal = Mode::Minimal.capabilities();
    assert_eq!(minimal, Capabilities::of(&[CommandPalette, Search]));
    for (mode, expected) in [
        (Mode::Development, &[Terminal, Diagnostics, Git][..]),
        (Mode::Writing, &[MarkdownPreview, WritingTools]),
        (Mode::Review, &[Diff, PullRequests]),
        (Mode::Worktree, &[Worktrees, PullRequests, Terminal]),
        (Mode::Debug, &[Debugger, Terminal]),
        (Mode::Assisted, &[Assistant, Diff]),
    ] {
        for capability in expected {
            assert!(
                mode.capabilities().contains(*capability),
                "{mode:?} {capability:?}"
            );
        }
    }
    let with_assistant: Vec<_> = Mode::ALL
        .into_iter()
        .filter(|m| m.capabilities().contains(Assistant))
        .collect();
    assert_eq!(with_assistant, [Mode::Assisted]);
    let with_debugger: Vec<_> = Mode::ALL
        .into_iter()
        .filter(|m| m.capabilities().contains(Debugger))
        .collect();
    assert_eq!(with_debugger, [Mode::Debug]);
}

#[test]
fn ids_are_unique_and_parse_back() {
    let ids: HashSet<_> = Capability::ALL.iter().map(|c| c.id()).collect();
    assert_eq!(ids.len(), Capability::ALL.len());
    for region in Region::ALL {
        assert_eq!(Region::from_id(region.id()), Some(*region));
    }
    assert_eq!(Region::from_id("desconhecida"), None);
}

#[test]
fn default_visibility_matches_each_mode() {
    assert_eq!(
        Mode::Minimal.default_regions(),
        Regions::of(&[Region::Notices]),
        "minimalista mostra só conteúdo, cursor e avisos"
    );
    assert_eq!(Mode::Development.default_regions(), Regions::all());
    for mode in Mode::ALL {
        assert!(mode.default_regions().contains(Region::Notices), "{mode:?}");
    }
    let focus = Mode::Focus.default_regions();
    assert!(!focus.contains(Region::SidePanel) && !focus.contains(Region::BottomPanel));
}

#[test]
fn initial_state_uses_the_selected_mode_and_its_defaults() {
    for mode in Mode::ALL {
        let state = EditorState::new(SessionId::from_raw(1), mode);
        assert_eq!(state.mode(), mode);
        assert_eq!(state.modes().visible_regions(mode), mode.default_regions());
        assert!(state.modes().overrides().is_empty());
    }
    let logging = LoggingPolicy::resolve(Some(&std::env::temp_dir()), None).unwrap();
    let app = Application::new(LaunchOptions::default(), Preferences::default(), logging);
    assert_eq!(app.state.mode(), Mode::Minimal);
}

#[test]
fn switching_reports_gained_and_lost_capabilities() {
    let mut state = running(Mode::Minimal);
    let switch = state.switch_mode(Mode::Development).unwrap();
    assert!(switch.changed());
    assert_eq!(switch.from, Mode::Minimal);
    assert_eq!(switch.to, Mode::Development);
    assert!(switch.gained.contains(Capability::Terminal));
    assert!(switch.lost.is_empty());
    assert_eq!(state.mode(), Mode::Development);

    let back = state.switch_mode(Mode::Writing).unwrap();
    assert!(back.lost.contains(Capability::Terminal));
    assert!(back.gained.contains(Capability::MarkdownPreview));
    assert!(!back.gained.contains(Capability::CommandPalette));

    let same = state.switch_mode(Mode::Writing).unwrap();
    assert!(!same.changed());
    assert!(same.gained.is_empty() && same.lost.is_empty());
}

#[test]
fn switching_is_allowed_while_starting_but_not_after_closing() {
    let mut state = EditorState::new(SessionId::from_raw(1), Mode::Minimal);
    state.switch_mode(Mode::Focus).unwrap();
    state.start().unwrap();
    state.request_quit().unwrap();
    assert_eq!(
        state.switch_mode(Mode::Development),
        Err(StateError::Closed)
    );
    assert_eq!(
        state.set_region_visible(Region::Tabs, true),
        Err(StateError::Closed)
    );
}

#[test]
fn switching_preserves_documents_and_pending_work() {
    let mut state = running(Mode::Minimal);
    let a = state.open_path("Cargo.toml").unwrap();
    state.finish_loading(a, Ok(())).unwrap();
    let b = state.open_path("ausente.rs").unwrap();
    state.finish_loading(b, Err(LoadFailure::NotFound)).unwrap();
    let c = state.open_untitled().unwrap();
    state.record_edit(a).unwrap();
    state.activate(a).unwrap();
    let ask = match state.request_close(a).unwrap() {
        Request::NeedsConfirmation(ask) => ask,
        other => panic!("{other:?}"),
    };

    let documents = state.documents().to_vec();
    for mode in Mode::ALL {
        state.switch_mode(mode).unwrap();
        assert_eq!(state.documents(), documents.as_slice());
        assert_eq!(state.active(), Some(a));
        assert_eq!(state.unsaved(), [a]);
        assert_eq!(state.pending_confirmation(), Some(&ask));
    }
    assert_eq!(
        state.confirm(ask.token, Decision::Discard),
        Ok(Request::Completed)
    );
    assert_eq!(
        state.documents().iter().map(|d| d.id()).collect::<Vec<_>>(),
        [b, c]
    );
}

#[test]
fn layout_adjustments_are_kept_per_mode() {
    let mut state = running(Mode::Development);
    state
        .set_region_visible(Region::BottomPanel, false)
        .unwrap();
    assert!(!state.modes().is_visible(Region::BottomPanel));

    state.switch_mode(Mode::Minimal).unwrap();
    assert!(!state.modes().is_visible(Region::LineNumbers));
    state.set_region_visible(Region::LineNumbers, true).unwrap();
    assert!(state.modes().is_visible(Region::LineNumbers));

    state.switch_mode(Mode::Development).unwrap();
    assert!(
        !state.modes().is_visible(Region::BottomPanel),
        "ajuste preservado"
    );
    assert!(state.modes().is_visible(Region::LineNumbers));
    assert!(
        state
            .modes()
            .visible_regions(Mode::Minimal)
            .contains(Region::LineNumbers)
    );

    state.reset_layout().unwrap();
    assert!(state.modes().is_visible(Region::BottomPanel));
    assert_eq!(
        state.modes().overrides(),
        [LayoutOverride {
            mode: Mode::Minimal,
            region: Region::LineNumbers,
            visible: true,
        }]
    );
}

#[test]
fn setting_a_region_back_to_default_removes_the_override() {
    let mut state = running(Mode::Focus);
    state.set_region_visible(Region::StatusBar, false).unwrap();
    state.set_region_visible(Region::StatusBar, true).unwrap();
    state.set_region_visible(Region::Tabs, false).unwrap();
    assert!(state.modes().overrides().is_empty());
}

#[test]
fn critical_notices_cannot_be_hidden() {
    let mut state = running(Mode::Minimal);
    let before = state.clone();
    assert_eq!(
        state.set_region_visible(Region::Notices, false),
        Err(StateError::RegionLocked(Region::Notices))
    );
    assert_eq!(state, before);
    assert!(state.set_region_visible(Region::Notices, true).is_ok());
    assert!(
        !StateError::RegionLocked(Region::Notices)
            .to_string()
            .is_empty()
    );
}

#[test]
fn modes_are_independent_of_frontend_and_keymap() {
    let logging = || LoggingPolicy::resolve(Some(&std::env::temp_dir()), None).unwrap();
    for presentation in [Presentation::Tui, Presentation::Gui] {
        for keymap in [
            Keymap::Classic,
            Keymap::Vim,
            Keymap::Helix,
            Keymap::Emacs,
            Keymap::Custom,
        ] {
            let options = LaunchOptions {
                mode: Some(Mode::Review),
                presentation: Some(presentation),
                keymap: Some(keymap),
                path: None,
            };
            let mut app = Application::with_session(
                options,
                Preferences::default(),
                logging(),
                SessionId::from_raw(1),
            );
            let reference = EditorState::new(SessionId::from_raw(1), Mode::Review);
            assert_eq!(app.state, reference);

            app.state.start().unwrap();
            app.state.switch_mode(Mode::Debug).unwrap();
            assert_eq!(app.preferences.presentation, presentation);
            assert_eq!(app.preferences.keymap, keymap);
        }
    }
}

#[test]
fn snapshot_carries_mode_and_layouts() {
    let mut state = running(Mode::Development);
    state.set_region_visible(Region::ToolPanel, false).unwrap();
    state.switch_mode(Mode::Writing).unwrap();
    state.set_region_visible(Region::LineNumbers, true).unwrap();

    let snapshot = state.snapshot();
    assert_eq!(snapshot.mode, Some(Mode::Writing));
    assert_eq!(
        snapshot.layouts,
        [
            LayoutOverride {
                mode: Mode::Development,
                region: Region::ToolPanel,
                visible: false,
            },
            LayoutOverride {
                mode: Mode::Writing,
                region: Region::LineNumbers,
                visible: true,
            },
        ]
    );

    let restored = EditorState::restore(SessionId::from_raw(2), None, snapshot.clone());
    assert_eq!(restored.mode(), Mode::Writing);
    assert_eq!(restored.modes(), state.modes());
    assert_eq!(restored.snapshot(), snapshot);
}

#[test]
fn explicit_mode_wins_but_layouts_are_restored() {
    let snapshot = SessionSnapshot {
        mode: Some(Mode::Writing),
        layouts: vec![
            LayoutOverride {
                mode: Mode::Focus,
                region: Region::StatusBar,
                visible: false,
            },
            LayoutOverride {
                mode: Mode::Minimal,
                region: Region::Notices,
                visible: false,
            },
        ],
        ..SessionSnapshot::default()
    };
    let state = EditorState::restore(SessionId::from_raw(1), Some(Mode::Focus), snapshot);
    assert_eq!(state.mode(), Mode::Focus);
    assert!(!state.modes().is_visible(Region::StatusBar));
    assert!(
        state
            .modes()
            .visible_regions(Mode::Minimal)
            .contains(Region::Notices),
        "ajuste inválido é ignorado"
    );
    assert_eq!(state.modes().overrides().len(), 1);
}
