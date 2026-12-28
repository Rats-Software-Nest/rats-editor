//! Edição no terminal (Frente K, parte 2).

use super::tests::{Fixture, ctrl, key, screen};
use super::*;
use rats_input::{Key, Modifiers};
use rte_core::modes::Mode;
use std::fs;

/// Digita `text` como o `rats-terminal` entrega: a tecla e depois o texto.
fn type_text(viewer: &mut Viewer, text: &str) {
    super::tests::typed(viewer, text);
}

fn text_of(viewer: &Viewer) -> String {
    let id = viewer.app.state.active().unwrap();
    viewer.texts.get(id).unwrap().editor.text()
}

#[test]
fn types_and_saves() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Development);
    key(&mut viewer, Key::End, Modifiers::default());
    type_text(&mut viewer, " Olá");
    let (lines, _) = screen(&viewer, 80, 8);
    assert!(lines.join("\n").contains("●"), "{}", lines.join("\n"));
    key(&mut viewer, Key::Char('s'), ctrl());
    assert_eq!(fs::read_to_string(&path).unwrap(), "# Projeto Olá\n");
    let (lines, _) = screen(&viewer, 80, 8);
    let all = lines.join("\n");
    assert!(all.contains("salvo"), "{all}");
    assert!(!all.contains("●"), "{all}");
}

#[test]
fn edits_undo_and_redo() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("src/main.rs"), Mode::Minimal);
    key(&mut viewer, Key::Down, Modifiers::default());
    key(&mut viewer, Key::End, Modifiers::default());
    type_text(&mut viewer, "\nx");
    // Nova linha mantém o recuo da anterior.
    assert!(text_of(&viewer).contains("\tprintln!(\"olá\");\n\tx\n"));
    key(&mut viewer, Key::Backspace, Modifiers::default());
    key(&mut viewer, Key::Char('z'), ctrl());
    assert!(text_of(&viewer).contains("\tx\n"));
    key(&mut viewer, Key::Char('y'), ctrl());
    assert!(!text_of(&viewer).contains("\tx\n"));
    key(&mut viewer, Key::Char('d'), ctrl());
    key(
        &mut viewer,
        Key::Up,
        Modifiers {
            alt: true,
            ..Modifiers::default()
        },
    );
    key(&mut viewer, Key::Tab, Modifiers::default());
    key(&mut viewer, Key::Delete, Modifiers::default());
    assert!(viewer.app.state.active_document().unwrap().is_modified());
}

#[test]
fn untitled_documents_ask_where_to_save() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    type_text(&mut viewer, "nota");
    key(&mut viewer, Key::Char('s'), ctrl());
    let (lines, cursor) = screen(&viewer, 60, 10);
    assert!(lines.join("\n").contains("Salvar como"));
    type_text(&mut viewer, "Notas.txt");
    let (_, after) = screen(&viewer, 60, 10);
    assert_eq!(after.unwrap().0, cursor.unwrap().0 + 9);
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(
        fs::read_to_string(fixture.project.path().join("Notas.txt")).unwrap(),
        "nota\n"
    );
    assert!(viewer.dialog.is_none());
    // Esc fecha a pergunta sem salvar.
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('s'), ctrl());
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert!(viewer.dialog.is_none());
    assert_eq!(viewer.app.state.documents().len(), 3);
}

#[test]
fn read_only_documents_refuse_typing() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("latin1.txt");
    fs::write(&path, b"caf\xe9\n").unwrap();
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    let before = text_of(&viewer);
    type_text(&mut viewer, "x");
    assert_eq!(text_of(&viewer), before);
    let (lines, _) = screen(&viewer, 60, 8);
    assert!(
        lines.join("\n").contains("somente leitura"),
        "{}",
        lines.join("\n")
    );
    // Mover o cursor continua possível.
    key(&mut viewer, Key::End, Modifiers::default());
}

#[test]
fn a_conflicting_save_offers_keep_or_reload() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    type_text(&mut viewer, "x");
    fs::write(&path, "# Mudado lá fora, com outro tamanho\n").unwrap();
    key(&mut viewer, Key::Char('s'), ctrl());
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(
        lines.join("\n").contains("[ Manter a minha versão ]"),
        "{}",
        lines.join("\n")
    );
    assert!(fs::read_to_string(&path).unwrap().starts_with("# Mudado"));
    // Manter a versão do editor (o botão antes de "Cancelar") e gravar por cima.
    key(&mut viewer, Key::Left, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    key(&mut viewer, Key::Char('s'), ctrl());
    assert_eq!(fs::read_to_string(&path).unwrap(), "x# Projeto\n");
}

#[test]
fn reloading_with_changes_asks_first() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    type_text(&mut viewer, "x");
    fs::write(&path, "# Novo conteúdo externo\n").unwrap();
    viewer.update(Event::Input(Input::Focus(true)));
    key(&mut viewer, Key::Char('r'), ctrl());
    assert_eq!(text_of(&viewer), "x# Projeto\n");
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(
        lines.join("\n").contains("Descartar e recarregar"),
        "{}",
        lines.join("\n")
    );
    key(&mut viewer, Key::Char('r'), ctrl());
    assert_eq!(text_of(&viewer), "# Novo conteúdo externo\n");
    assert!(!viewer.app.state.active_document().unwrap().is_modified());
}

#[test]
fn save_as_asks_before_replacing_a_file() {
    let fixture = Fixture::new();
    let readme = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&fixture.project.path().join("src/main.rs"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    type_text(&mut viewer, "x");
    key(&mut viewer, Key::Char('s'), ctrl());
    type_text(&mut viewer, "README.md\n");
    assert_eq!(fs::read_to_string(&readme).unwrap(), "# Projeto\n");
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(
        lines.join("\n").contains("já existe"),
        "{}",
        lines.join("\n")
    );
    // "Cancelar" volta ao caminho digitado, sem gravar.
    key(&mut viewer, Key::Escape, Modifiers::default());
    assert!(matches!(
        &viewer.dialog.as_ref().unwrap().kind,
        super::dialog::Modal::SaveAs { input, .. } if input == "README.md"
    ));
    key(&mut viewer, Key::Enter, Modifiers::default());
    // Segurar o Enter não confirma; escolher "Substituir" e tocar, sim.
    key(&mut viewer, Key::Left, Modifiers::default());
    viewer.update(Event::Input(Input::Key(
        rats_input::Chord {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
        KeyState::Repeat,
    )));
    assert_eq!(fs::read_to_string(&readme).unwrap(), "# Projeto\n");
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(fs::read_to_string(&readme).unwrap(), "x\n");
}

#[cfg(unix)]
#[test]
fn save_as_refuses_links_out_of_the_project() {
    let fixture = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), fixture.project.path().join("fora")).unwrap();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    type_text(&mut viewer, "x");
    key(&mut viewer, Key::Char('s'), ctrl());
    type_text(&mut viewer, "fora/novo.txt\n");
    assert!(!outside.path().join("novo.txt").exists());
    let (lines, _) = screen(&viewer, 140, 12);
    assert!(
        lines.join("\n").contains("não pode ser"),
        "{}",
        lines.join("\n")
    );
}

#[test]
fn holding_enter_after_saving_types_nothing() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('s'), ctrl());
    type_text(&mut viewer, "nova.txt\n");
    let repeat = Event::Input(Input::Key(
        rats_input::Chord {
            key: Key::Enter,
            modifiers: Modifiers::default(),
        },
        KeyState::Repeat,
    ));
    viewer.update(repeat.clone());
    viewer.update(repeat);
    assert_eq!(text_of(&viewer), "");
    assert!(!viewer.app.state.active_document().unwrap().is_modified());
}

#[test]
fn holding_ctrl_q_keeps_the_confirmation() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    type_text(&mut viewer, "x");
    key(&mut viewer, Key::Char('q'), ctrl());
    viewer.update(Event::Input(Input::Key(
        rats_input::Chord {
            key: Key::Char('q'),
            modifiers: ctrl(),
        },
        KeyState::Repeat,
    )));
    let (lines, _) = screen(&viewer, 120, 12);
    assert!(lines.join("\n").contains("Sair sem salvar"));
    key(&mut viewer, Key::Char('q'), ctrl());
    assert_eq!(
        viewer.app.state.lifecycle(),
        rte_core::app::Lifecycle::Closed
    );
}

#[test]
fn a_new_document_takes_the_focus_from_the_explorer() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    screen(&viewer, 100, 10);
    key(&mut viewer, Key::Char('e'), ctrl());
    key(&mut viewer, Key::Char('n'), ctrl());
    type_text(&mut viewer, "abc");
    assert_eq!(text_of(&viewer), "abc");
}

#[test]
fn reloading_from_the_conflict_dialog_asks_before_discarding() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("README.md");
    let mut viewer = fixture.viewer(&path, Mode::Minimal);
    type_text(&mut viewer, "x");
    fs::write(&path, "# Mudado lá fora, com outro tamanho\n").unwrap();
    key(&mut viewer, Key::Char('s'), ctrl());
    // "Cancelar" vem escolhido; Tab dá a volta até "Recarregar".
    key(&mut viewer, Key::Tab, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(text_of(&viewer), "x# Projeto\n");
    let (lines, _) = screen(&viewer, 100, 12);
    assert!(
        lines.join("\n").contains("Descartar e recarregar"),
        "{}",
        lines.join("\n")
    );
    key(
        &mut viewer,
        Key::Tab,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    );
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(text_of(&viewer), "# Mudado lá fora, com outro tamanho\n");
    assert!(viewer.dialog.is_none());
}

#[test]
fn holding_backspace_clears_the_save_as_path() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    key(&mut viewer, Key::Char('s'), ctrl());
    type_text(&mut viewer, "abc");
    let repeat = |key: Key| {
        Event::Input(Input::Key(
            rats_input::Chord {
                key,
                modifiers: Modifiers::default(),
            },
            KeyState::Repeat,
        ))
    };
    // Letra segurada: a repetição da tecla e o texto, como o host entrega.
    viewer.update(repeat(Key::Char('d')));
    viewer.update(Event::Input(Input::Text("d".into())));
    key(&mut viewer, Key::Backspace, Modifiers::default());
    viewer.update(repeat(Key::Backspace));
    viewer.update(repeat(Key::Backspace));
    assert!(matches!(
        &viewer.dialog.as_ref().unwrap().kind,
        super::dialog::Modal::SaveAs { input, .. } if input == "a"
    ));
}

#[cfg(unix)]
#[test]
fn replacing_checks_the_target_again() {
    let fixture = Fixture::new();
    let outside = tempfile::tempdir().unwrap();
    let target = fixture.project.path().join("alvo.txt");
    fs::write(&target, "antes\n").unwrap();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('n'), ctrl());
    type_text(&mut viewer, "x");
    key(&mut viewer, Key::Char('s'), ctrl());
    type_text(&mut viewer, "alvo.txt\n");
    // Enquanto o diálogo de substituição está aberto, o destino vira um link
    // para fora do projeto.
    fs::remove_file(&target).unwrap();
    fs::write(outside.path().join("fora.txt"), "fora\n").unwrap();
    std::os::unix::fs::symlink(outside.path().join("fora.txt"), &target).unwrap();
    key(&mut viewer, Key::Left, Modifiers::default());
    key(&mut viewer, Key::Enter, Modifiers::default());
    assert_eq!(
        fs::read_to_string(outside.path().join("fora.txt")).unwrap(),
        "fora\n"
    );
    assert!(matches!(
        &viewer.dialog.as_ref().unwrap().kind,
        super::dialog::Modal::SaveAs { error: Some(_), .. }
    ));
}

#[test]
fn text_events_keep_case_and_are_not_doubled() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    // Caps Lock: a tecla chega em minúscula, sem Shift; o texto, em maiúscula.
    key(&mut viewer, Key::Char('a'), Modifiers::default());
    viewer.update(Event::Input(Input::Text("A".into())));
    // Acento composto e IME confirmam texto sem tecla correspondente.
    viewer.update(Event::Input(Input::Text("é漢".into())));
    assert_eq!(text_of(&viewer), "Aé漢# Projeto\n");
    // Com o explorador em foco, texto não vai para o documento.
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Development);
    screen(&viewer, 100, 10);
    key(&mut viewer, Key::Char('e'), ctrl());
    viewer.update(Event::Input(Input::Text("x".into())));
    assert_eq!(text_of(&viewer), "# Projeto\n");
    // Terminal estreito esconde o explorador: o texto volta para o documento.
    screen(&viewer, 30, 10);
    viewer.update(Event::Input(Input::Text("y".into())));
    assert_eq!(text_of(&viewer), "y# Projeto\n");
}

#[test]
fn copying_asks_the_host_for_the_clipboard() {
    use rats_runtime::View;
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('a'), ctrl());
    key(&mut viewer, Key::Char('c'), ctrl());
    assert_eq!(
        viewer.take_clipboard_request(),
        Some(rats_runtime::Clipboard::Write("# Projeto\n".into()))
    );
    assert_eq!(viewer.take_clipboard_request(), None);
    viewer.update(Event::Input(Input::ClipboardError("negado".into())));
    let (lines, _) = screen(&viewer, 120, 8);
    assert!(
        lines.join("\n").contains("recusou a cópia"),
        "{}",
        lines.join("\n")
    );
}

#[test]
fn text_after_closing_the_palette_is_not_lost() {
    let fixture = Fixture::new();
    let mut viewer = fixture.viewer(&fixture.project.path().join("README.md"), Mode::Minimal);
    key(&mut viewer, Key::Char('p'), ctrl());
    key(&mut viewer, Key::Escape, Modifiers::default());
    // Texto confirmado pelo IME, sem tecla antes.
    viewer.update(Event::Input(Input::Text("ã".into())));
    assert_eq!(text_of(&viewer), "ã# Projeto\n");
}
