//! Testes da interface lógica (Frente G).

use rte_core::{
    app::{Decision, DocumentId, EditorState, LoadFailure, Request, SessionId},
    commands::{CommandRegistry, ids},
    config::{Layer, Preferences, Source, Value, resolve},
    modes::{Flag, Mode, Region},
    ui::UiError,
    ui::{
        Dialog, DialogKind, Dock, Entry, EntryKind, Explorer, Focus, Interface, Level,
        NOTIFICATION_LIMIT, Notifications, Orientation, PaletteAction, PaletteKind, PanelId, Part,
        ProjectFiles, Response, fuzzy_score,
    },
};
use std::{collections::HashSet, io, path::PathBuf};

fn running(mode: Mode) -> EditorState {
    let mut state = EditorState::new(SessionId::from_raw(1), mode);
    state.start().unwrap();
    state
}

fn ready(state: &mut EditorState, path: &str) -> DocumentId {
    let id = state.open_path(path).unwrap();
    state.finish_loading(id, Ok(())).unwrap();
    id
}

fn observed(state: &EditorState) -> Interface {
    let mut ui = Interface::new();
    ui.observe(state);
    ui.take_changes();
    ui
}

// --- Painéis ---

#[test]
fn panel_registry_is_consistent() {
    let ids: HashSet<_> = PanelId::ALL.iter().map(|p| p.info().id).collect();
    assert_eq!(ids.len(), PanelId::ALL.len());
    for &panel in PanelId::ALL {
        assert_eq!(PanelId::from_id(panel.info().id), Some(panel));
        assert!(!panel.info().name.is_empty());
    }
    for dock in Dock::ALL {
        assert!(PanelId::in_dock(dock).count() > 0);
    }
    assert_eq!(PanelId::from_id("nope"), None);
}

#[test]
fn visibility_follows_mode_regions_and_capabilities() {
    let state = running(Mode::Development);
    let ui = observed(&state);
    assert_eq!(
        ui.visible_panels(&state),
        [PanelId::Explorer, PanelId::Outline, PanelId::Terminal]
    );

    let minimal = running(Mode::Minimal);
    assert!(ui.visible_panels(&minimal).is_empty());

    // Escrita mostra só o painel lateral.
    let writing = running(Mode::Writing);
    assert_eq!(ui.visible_panels(&writing), [PanelId::Explorer]);
}

#[test]
fn show_panel_reveals_its_region_and_takes_focus() {
    let mut state = running(Mode::Minimal);
    let mut ui = observed(&state);
    assert_eq!(
        ui.show_panel(PanelId::Explorer, &mut state),
        Err(UiError::PanelUnavailable(PanelId::Explorer))
    );
    ui.show_panel(PanelId::Search, &mut state).unwrap();
    assert!(state.modes().is_visible(Region::SidePanel));
    assert_eq!(ui.visible_panels(&state), [PanelId::Search]);
    assert_eq!(ui.focus(&state), Focus::Panel(PanelId::Search));
    assert_eq!(ui.active_panel(&state), Some(PanelId::Search));

    ui.toggle_panel(PanelId::Search, &mut state).unwrap();
    assert!(!state.modes().is_visible(Region::SidePanel));
    assert_eq!(ui.focus(&state), Focus::Editor);
    assert_eq!(ui.active_panel(&state), None);
}

#[test]
fn panel_choice_survives_modes_that_lack_it_and_focus_falls_back() {
    let mut state = running(Mode::Development);
    let mut ui = observed(&state);
    ui.show_panel(PanelId::SourceControl, &mut state).unwrap();

    state.switch_mode(Mode::Writing).unwrap();
    ui.observe(&state);
    assert_eq!(ui.visible_panels(&state), [PanelId::Explorer]);
    assert_eq!(ui.focus(&state), Focus::Editor);
    assert!(ui.take_changes().contains(Part::Focus));

    state.switch_mode(Mode::Development).unwrap();
    ui.observe(&state);
    assert_eq!(ui.visible_panels(&state)[0], PanelId::SourceControl);
    assert_eq!(
        ui.focus_panel(PanelId::Debugger, &state),
        Err(UiError::PanelHidden(PanelId::Debugger))
    );
    ui.focus_panel(PanelId::Terminal, &state).unwrap();
    assert_eq!(ui.focus(&state), Focus::Panel(PanelId::Terminal));
}

#[test]
fn dialogs_and_palette_take_focus_in_order() {
    let mut state = running(Mode::Development);
    let id = ready(&mut state, "/p/a.rs");
    state.record_edit(id).unwrap();
    let mut ui = observed(&state);
    ui.focus_panel(PanelId::Explorer, &state).unwrap();

    ui.open_palette(">");
    assert_eq!(ui.focus(&state), Focus::Palette);
    assert!(matches!(
        state.request_close(id).unwrap(),
        Request::NeedsConfirmation(_)
    ));
    assert_eq!(ui.focus(&state), Focus::Dialog);
    ui.close_palette();
    assert_eq!(ui.focus(&state), Focus::Dialog);
}

// --- Grupos ---

#[test]
fn new_documents_join_the_active_group() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = Interface::new();
    ui.observe(&state);
    let group = ui.groups().active_group();
    assert_eq!(group.documents(), [a, b]);
    assert_eq!(group.active(), Some(b));
    let tabs = ui.tabs(group.id(), &state).unwrap();
    assert_eq!(tabs.iter().filter(|t| t.active).count(), 1);
}

#[test]
fn split_move_and_close_groups() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();

    let second = ui.split(Orientation::Vertical);
    assert_eq!(ui.groups().groups().len(), 2);
    assert_eq!(ui.groups().orientation(), Orientation::Vertical);
    assert_eq!(ui.groups().group(second).unwrap().documents(), [b]);
    assert_eq!(ui.groups().containing(b), [first, second]);

    ui.move_to_group(a, first, second, &state).unwrap();
    assert_eq!(ui.groups().containing(a), [second]);
    assert_eq!(
        ui.move_to_group(a, first, second, &state),
        Err(UiError::NotInGroup(a, first))
    );

    let c = ready(&mut state, "/p/c.rs");
    ui.observe(&state);
    assert_eq!(ui.groups().containing(c), [second]);

    ui.close_group(second).unwrap();
    assert_eq!(ui.groups().groups().len(), 1);
    let only = ui.groups().active_group();
    assert_eq!(only.id(), first);
    for id in [a, b, c] {
        assert!(only.contains(id));
    }
    assert_eq!(ui.close_group(first), Err(UiError::LastGroup));
}

#[test]
fn closing_documents_updates_groups() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();
    let second = ui.split(Orientation::Horizontal);
    ui.move_to_group(b, first, second, &state).unwrap();
    assert_eq!(ui.groups().groups().len(), 2);

    // b só está no segundo grupo; fechar b o esvazia e o remove.
    assert_eq!(state.request_close(b).unwrap(), Request::Completed);
    ui.observe(&state);
    assert_eq!(ui.groups().groups().len(), 1);
    assert_eq!(ui.groups().active_group().documents(), [a]);

    // Um grupo recém-criado vazio não some na sincronização.
    assert_eq!(state.request_close(a).unwrap(), Request::Completed);
    ui.observe(&state);
    ui.split(Orientation::Horizontal);
    ui.observe(&state);
    assert_eq!(ui.groups().groups().len(), 2);
}

#[test]
fn focusing_a_group_activates_its_document() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();
    let second = ui.split(Orientation::Horizontal);
    ui.show_in_group(a, second, &mut state).unwrap();
    assert_eq!(state.active(), Some(a));

    ui.focus_group(first, &mut state).unwrap();
    assert_eq!(state.active(), Some(b));
    assert_eq!(ui.groups().active(), first);
    let unknown = ui.split(Orientation::Horizontal);
    ui.close_group(unknown).unwrap();
    assert_eq!(
        ui.focus_group(unknown, &mut state),
        Err(UiError::UnknownGroup(unknown))
    );

    let views = ui.documents(&state);
    let view = views.iter().find(|v| v.id == a).unwrap();
    assert_eq!(view.groups, [first, second]);
    assert_eq!(view.path, Some(PathBuf::from("/p/a.rs")));
}

// --- Notificações ---

#[test]
fn notifications_keep_errors_when_full() {
    let mut center = Notifications::default();
    let error = center.push(Level::Error, "erro");
    for index in 0..NOTIFICATION_LIMIT {
        center.push(Level::Info, format!("info {index}"));
    }
    assert_eq!(center.len(), NOTIFICATION_LIMIT);
    let first = center.items().next().unwrap();
    assert_eq!(first.id, error);
    assert!(first.sticky);
    assert_eq!(center.count(Level::Error), 1);
    assert!(center.dismiss(error));
    assert!(!center.dismiss(error));
    assert!(center.clear());
    assert!(center.is_empty());
}

#[test]
fn settings_issues_become_warnings_without_values() {
    let layer = Layer::new(Source::Workspace)
        .with("logging.directory", Value::Text("/segredo".into()))
        .with("text.tab-width", Value::Integer(99));
    let resolution = resolve([layer]);
    let mut ui = Interface::new();
    ui.take_changes();
    ui.notify_settings_issues(&resolution.issues);
    assert_eq!(ui.notifications().count(Level::Warning), 2);
    let messages: Vec<_> = ui
        .notifications()
        .items()
        .map(|n| n.message.clone())
        .collect();
    assert!(messages[0].contains("logging.directory"));
    assert!(messages[0].contains("workspace"));
    assert!(messages.iter().all(|m| !m.contains("segredo")));
    let changes = ui.take_changes();
    assert!(changes.contains(Part::Notifications) && changes.contains(Part::Status));
}

// --- Diálogos ---

#[test]
fn confirmation_dialog_defaults_to_cancel_and_names_documents() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    state.record_edit(a).unwrap();
    state.record_edit(b).unwrap();
    let Request::NeedsConfirmation(confirmation) = state.request_quit().unwrap() else {
        panic!("esperava confirmação");
    };
    let dialog = Dialog::confirmation(&confirmation, &state);
    assert_eq!(dialog.title, "Sair do editor");
    assert!(dialog.message.contains("a.rs") && dialog.message.contains("b.rs"));
    let default = &dialog.buttons[dialog.default_button];
    assert_eq!(default.response, Response::Decision(Decision::Cancel));
    assert!(matches!(dialog.kind, DialogKind::Confirmation(_)));
}

#[test]
fn messages_wait_behind_confirmations() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    state.record_edit(a).unwrap();
    let mut ui = observed(&state);
    ui.show_message("Aviso", "Algo aconteceu");
    assert_eq!(ui.dialog(&state).unwrap().title, "Aviso");

    let Request::NeedsConfirmation(confirmation) = state.request_close(a).unwrap() else {
        panic!("esperava confirmação");
    };
    assert!(matches!(
        ui.dialog(&state).unwrap().kind,
        DialogKind::Confirmation(_)
    ));
    assert_eq!(ui.acknowledge_message(&state), Err(UiError::NoMessage));

    state.confirm(confirmation.token, Decision::Cancel).unwrap();
    assert_eq!(ui.dialog(&state).unwrap().title, "Aviso");
    ui.acknowledge_message(&state).unwrap();
    assert!(ui.dialog(&state).is_none());
    assert_eq!(ui.acknowledge_message(&state), Err(UiError::NoMessage));
}

// --- Status ---

#[test]
fn status_reports_mode_document_and_counts() {
    let mut state = running(Mode::Development);
    let ui = observed(&state);
    let preferences = Preferences::default();
    let ids = |state: &EditorState, ui: &Interface| -> Vec<&'static str> {
        ui.status(state, &preferences)
            .iter()
            .map(|i| i.id)
            .collect()
    };
    assert_eq!(ids(&state, &ui), ["mode", "keymap"]);

    let a = ready(&mut state, "/p/a.rs");
    state.record_edit(a).unwrap();
    let items = ui.status(&state, &preferences);
    assert_eq!(items[0].text, "Desenvolvimento");
    assert_eq!(items[1].text, "a.rs ●");
    assert!(
        items
            .iter()
            .any(|i| i.id == "unsaved" && i.text == "1 não salvo")
    );

    let b = state.open_path("/p/b.rs").unwrap();
    state
        .finish_loading(b, Err(LoadFailure::from_io(io::ErrorKind::NotFound)))
        .unwrap();
    state.activate(b).unwrap();
    let items = ui.status(&state, &preferences);
    assert!(
        items
            .iter()
            .any(|i| i.id == "document-state" && i.text == "falha ao abrir")
    );
}

// --- Paleta ---

#[test]
fn palette_prefixes_select_the_kind() {
    let mut ui = Interface::new();
    for (query, kind) in [
        ("", PaletteKind::Files),
        ("main", PaletteKind::Files),
        (">dev", PaletteKind::Commands),
        ("@fn", PaletteKind::LocalSymbols),
        ("#Tipo", PaletteKind::ProjectSymbols),
        (":12", PaletteKind::Line),
        ("?", PaletteKind::Help),
        ("/todo", PaletteKind::Content),
    ] {
        ui.open_palette(query);
        assert_eq!(ui.palette().unwrap().kind(), kind, "{query}");
    }
    assert!(!PaletteKind::Content.is_supported());
    assert!(PaletteKind::LocalSymbols.is_supported() && PaletteKind::LocalSymbols.is_external());
    assert!(!PaletteKind::Commands.is_external());
    assert!(PaletteKind::Commands.is_supported());
}

#[test]
fn palette_lists_available_commands_by_relevance() {
    let state = running(Mode::Minimal);
    let registry = CommandRegistry::builtin();
    let mut ui = Interface::new();
    ui.open_palette(">desenv");
    let palette = ui.palette().unwrap();
    let results = palette.results(&state, &registry);
    assert_eq!(results[0].action, PaletteAction::Command(ids::MODE_DEV));
    assert_eq!(
        palette.accept(&state, &registry),
        Some(PaletteAction::Command(ids::MODE_DEV))
    );

    // Sem documentos, comandos de documento ficam de fora.
    ui.palette_mut().unwrap().set_query(">");
    let all = ui.palette().unwrap().results(&state, &registry);
    assert!(
        all.iter()
            .all(|i| i.action != PaletteAction::Command(ids::CLOSE_DOCUMENT))
    );
    assert!(
        all.iter()
            .all(|i| i.action != PaletteAction::Command(ids::MODE_MINIMAL))
    );
}

#[test]
fn palette_files_lines_and_help() {
    let mut state = running(Mode::Development);
    let registry = CommandRegistry::builtin();
    let a = ready(&mut state, "/p/main.rs");
    let old = ready(&mut state, "/p/old.rs");
    assert_eq!(state.request_close(old).unwrap(), Request::Completed);

    let mut ui = Interface::new();
    ui.open_palette("");
    let files = ui.palette().unwrap().results(&state, &registry);
    assert_eq!(files[0].action, PaletteAction::Document(a));
    assert_eq!(
        files[1].action,
        PaletteAction::Open(PathBuf::from("/p/old.rs"))
    );

    ui.palette_mut().unwrap().set_query("old");
    let files = ui.palette().unwrap().results(&state, &registry);
    assert_eq!(files.len(), 1);

    ui.palette_mut().unwrap().set_query(":12:4");
    assert_eq!(
        ui.palette().unwrap().accept(&state, &registry),
        Some(PaletteAction::GoToLine {
            line: 12,
            column: Some(4)
        })
    );
    for invalid in [":0", ":x", ":3:"] {
        ui.palette_mut().unwrap().set_query(invalid);
        assert!(
            ui.palette().unwrap().results(&state, &registry).is_empty(),
            "{invalid}"
        );
    }

    ui.palette_mut().unwrap().set_query("?");
    let help = ui.palette().unwrap().results(&state, &registry);
    assert_eq!(help.len(), PaletteKind::ALL.len() - 1);
    assert_eq!(
        help[0].action,
        PaletteAction::SwitchKind(PaletteKind::Files)
    );

    ui.palette_mut().unwrap().set_query("@x");
    assert!(ui.palette().unwrap().results(&state, &registry).is_empty());
    assert_eq!(ui.palette().unwrap().accept(&state, &registry), None);
}

#[test]
fn palette_searches_project_files() {
    let mut state = running(Mode::Development);
    let registry = CommandRegistry::builtin();
    let open = ready(&mut state, "/p/src/main.rs");
    let files = [
        PathBuf::from("src/main.rs"),
        PathBuf::from("src/app/state.rs"),
        PathBuf::from("Cargo.toml"),
    ];
    let project = Some(ProjectFiles {
        root: std::path::Path::new("/p"),
        files: &files,
    });
    let mut ui = Interface::new();
    ui.open_palette("");
    let all = ui
        .palette()
        .unwrap()
        .results_with(&state, &registry, project);
    // O arquivo aberto aparece uma vez só, como documento.
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].action, PaletteAction::Document(open));
    ui.palette_mut().unwrap().set_query("state");
    let found = ui
        .palette()
        .unwrap()
        .results_with(&state, &registry, project);
    assert_eq!(found[0].label, "state.rs");
    assert_eq!(found[0].detail, "src/app/state.rs");
    assert_eq!(
        ui.palette()
            .unwrap()
            .accept_with(&state, &registry, project),
        Some(PaletteAction::Open(PathBuf::from("/p/src/app/state.rs")))
    );
}

#[test]
fn palette_selection_wraps() {
    let mut ui = Interface::new();
    ui.open_palette("");
    let palette = ui.palette_mut().unwrap();
    palette.move_selection(-1, 3);
    assert_eq!(palette.selected(), 2);
    palette.move_selection(1, 3);
    assert_eq!(palette.selected(), 0);
    palette.move_selection(5, 0);
    assert_eq!(palette.selected(), 0);
}

#[test]
fn fuzzy_score_prefers_word_starts_and_runs() {
    assert_eq!(fuzzy_score("", "qualquer"), Some(0));
    assert_eq!(fuzzy_score("xyz", "abc"), None);
    assert_eq!(fuzzy_score("ba", "ab"), None);
    let start = fuzzy_score("mo", "modo foco").unwrap();
    let middle = fuzzy_score("mo", "ramo").unwrap();
    assert!(start > middle);
    assert!(fuzzy_score("MD", "modo desenvolvimento").is_some());
}

// --- Explorador ---

fn entry(path: &str, kind: EntryKind) -> Entry {
    Entry {
        path: PathBuf::from(path),
        kind,
    }
}

#[test]
fn explorer_builds_a_sorted_tree_without_disk_access() {
    let mut explorer = Explorer::new("/p");
    explorer.set_entries([
        entry("src/main.rs", EntryKind::File),
        entry("README.md", EntryKind::File),
        entry("docs", EntryKind::Directory),
        entry(".git/config", EntryKind::File),
        entry("/etc/passwd", EntryKind::File),
        entry("../fora", EntryKind::File),
        entry("Cargo.toml", EntryKind::File),
    ]);
    let state = running(Mode::Development);
    let names = |explorer: &Explorer| -> Vec<String> {
        explorer
            .rows(&state)
            .iter()
            .map(|row| format!("{}{}", "  ".repeat(row.depth), row.name.to_string_lossy()))
            .collect()
    };
    assert_eq!(names(&explorer), ["docs", "src", "Cargo.toml", "README.md"]);

    assert!(explorer.toggle(std::path::Path::new("src")));
    assert!(explorer.toggle(std::path::Path::new("docs")));
    assert!(!explorer.toggle(std::path::Path::new("README.md")));
    assert_eq!(
        names(&explorer),
        ["docs", "src", "  main.rs", "Cargo.toml", "README.md"]
    );

    explorer.set_show_hidden(true);
    assert_eq!(names(&explorer)[0], ".git");
}

#[test]
fn explorer_marks_open_documents_and_reveals_them() {
    let mut state = running(Mode::Development);
    let id = ready(&mut state, "/p/src/main.rs");
    state.record_edit(id).unwrap();
    let mut explorer = Explorer::new("/p");
    explorer.set_entries([
        entry("src/main.rs", EntryKind::File),
        entry("src/lib.rs", EntryKind::File),
    ]);
    assert!(explorer.reveal(std::path::Path::new("src/main.rs")));
    assert!(!explorer.reveal(std::path::Path::new("nada.rs")));
    let rows = explorer.rows(&state);
    let main = rows.iter().find(|r| r.name == "main.rs").unwrap();
    assert!(main.open && main.modified && main.selected);
    let lib = rows.iter().find(|r| r.name == "lib.rs").unwrap();
    assert!(!lib.open && !lib.selected);

    explorer.move_selection(-1);
    assert_eq!(
        explorer.selected(),
        Some(std::path::Path::new("src/lib.rs"))
    );
    explorer.move_selection(-10);
    assert_eq!(explorer.selected(), Some(std::path::Path::new("src")));

    // Atualizar as entradas mantém a expansão e descarta seleção sumida.
    explorer.set_entries([entry("src/main.rs", EntryKind::File)]);
    assert!(explorer.is_expanded(std::path::Path::new("src")));
    explorer.set_entries([entry("outro.rs", EntryKind::File)]);
    assert_eq!(explorer.selected(), None);
    assert!(!explorer.is_expanded(std::path::Path::new("src")));
}

// --- Contrato de atualização ---

#[test]
fn changes_report_only_what_moved() {
    let mut state = running(Mode::Development);
    let mut ui = Interface::new();
    assert_eq!(ui.take_changes().len(), Part::ALL.len());
    ui.observe(&state);
    ui.take_changes();
    ui.observe(&state);
    assert!(ui.take_changes().is_empty());

    let a = ready(&mut state, "/p/a.rs");
    ui.observe(&state);
    let changes = ui.take_changes();
    for part in [Part::Tabs, Part::Documents, Part::Status, Part::Explorer] {
        assert!(changes.contains(part), "{part:?}");
    }
    assert!(!changes.contains(Part::Layout));

    state.switch_mode(Mode::Focus).unwrap();
    ui.observe(&state);
    let changes = ui.take_changes();
    assert!(changes.contains(Part::Layout) && !changes.contains(Part::Tabs));

    state.record_edit(a).unwrap();
    state.request_close(a).unwrap();
    ui.observe(&state);
    assert!(ui.take_changes().contains(Part::Dialog));

    ui.notify(Level::Info, "oi");
    assert!(ui.take_changes().contains(Part::Notifications));
    ui.open_palette(">");
    assert!(ui.take_changes().contains(Part::Palette));
}

// --- Correções do code review ---

#[test]
fn refused_focus_group_changes_nothing() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();
    let second = ui.split(Orientation::Horizontal);
    assert_eq!(ui.groups().group(second).unwrap().active(), Some(a));
    ui.focus_group(first, &mut state).unwrap();
    ui.take_changes();

    let mut closed = EditorState::new(SessionId::from_raw(2), Mode::Development);
    closed.abort_startup().unwrap();
    assert!(ui.focus_group(second, &mut closed).is_err());
    assert_eq!(ui.groups().active(), first);
    assert!(ui.take_changes().is_empty());
}

#[test]
fn removing_a_group_marks_layout_and_focus() {
    let mut state = running(Mode::Development);
    ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();
    let second = ui.split(Orientation::Horizontal);
    ui.move_to_group(b, first, second, &state).unwrap();
    ui.observe(&state);
    ui.take_changes();

    assert_eq!(state.request_close(b).unwrap(), Request::Completed);
    ui.observe(&state);
    let changes = ui.take_changes();
    assert!(changes.contains(Part::Layout) && changes.contains(Part::Focus));
    assert_eq!(ui.groups().active(), first);
}

#[test]
fn closing_the_active_tab_of_a_group_selects_its_neighbour() {
    let mut state = running(Mode::Development);
    let docs: Vec<_> = ["a", "b", "c", "d"]
        .iter()
        .map(|name| ready(&mut state, &format!("/p/{name}.rs")))
        .collect();
    let mut ui = observed(&state);
    let first = ui.groups().active();
    // O segundo grupo fica ativo; o primeiro guarda d como ativo.
    ui.split(Orientation::Horizontal);
    ui.show_in_group(docs[0], ui.groups().active(), &mut state)
        .unwrap();
    ui.observe(&state);
    assert_eq!(ui.groups().group(first).unwrap().active(), Some(docs[3]));

    assert_eq!(state.request_close(docs[3]).unwrap(), Request::Completed);
    ui.observe(&state);
    assert_eq!(ui.groups().group(first).unwrap().active(), Some(docs[2]));
}

#[test]
fn activating_a_document_of_another_group_moves_the_active_group() {
    let mut state = running(Mode::Development);
    let a = ready(&mut state, "/p/a.rs");
    let b = ready(&mut state, "/p/b.rs");
    let mut ui = observed(&state);
    let first = ui.groups().active();
    let second = ui.split(Orientation::Horizontal);
    ui.move_to_group(b, first, second, &state).unwrap();
    ui.focus_group(first, &mut state).unwrap();
    ui.observe(&state);
    ui.take_changes();
    assert_eq!(state.active(), Some(a));

    state.activate(b).unwrap();
    ui.observe(&state);
    assert_eq!(ui.groups().active(), second);
    assert!(ui.take_changes().contains(Part::Focus));
}

#[test]
fn open_palette_is_redrawn_when_documents_change() {
    let mut state = running(Mode::Development);
    let mut ui = observed(&state);
    ui.open_palette("");
    ui.take_changes();
    let a = ready(&mut state, "/p/a.rs");
    ui.observe(&state);
    assert!(ui.take_changes().contains(Part::Palette));

    assert_eq!(state.request_close(a).unwrap(), Request::Completed);
    ui.observe(&state);
    assert!(ui.take_changes().contains(Part::Palette));

    ui.close_palette();
    ready(&mut state, "/p/b.rs");
    ui.take_changes();
    ui.observe(&state);
    assert!(!ui.take_changes().contains(Part::Palette));
}
