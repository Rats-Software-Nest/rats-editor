//! Comportamento do editor de texto (Frente J).

use rte_text::{
    Direction, EditOptions, LineEnding, Position, SaveOptions, SearchOptions, Selection, TextEditor,
};

fn editor(text: &str) -> TextEditor {
    TextEditor::from_text(text, LineEnding::Lf, EditOptions::default())
}

/// Editor com o cursor no primeiro `|` do texto (que é removido).
fn at(text: &str) -> TextEditor {
    let cursor = text.find('|').expect("marcador de cursor");
    let mut editor = editor(&text.replacen('|', "", 1));
    editor.set_selection(Selection::cursor(cursor));
    editor
}

#[test]
fn typing_is_one_undo_step_until_the_cursor_moves() {
    let mut e = editor("");
    for c in ["o", "l", "á"] {
        e.insert(c);
    }
    e.move_left(false);
    e.insert("x");
    assert_eq!(e.text(), "olxá");
    e.undo();
    assert_eq!(e.text(), "olá");
    e.undo();
    assert_eq!(e.text(), "");
    assert!(!e.undo());
    e.redo();
    e.redo();
    assert_eq!(e.text(), "olxá");
    assert_eq!(e.selection(), Selection::cursor(3));
}

#[test]
fn backspace_and_delete_remove_whole_graphemes() {
    let mut e = at("ae\u{301}|👍🏽b");
    e.delete_backward();
    assert_eq!(e.text(), "a👍🏽b");
    e.delete_forward();
    assert_eq!(e.text(), "ab");
    e.undo();
    assert_eq!(e.text(), "a👍🏽b");
    e.undo();
    assert_eq!(e.text(), "ae\u{301}👍🏽b");
}

#[test]
fn consecutive_backspaces_group_but_selection_deletes_do_not() {
    let mut e = at("abcd|");
    e.delete_backward();
    e.delete_backward();
    assert_eq!(e.text(), "ab");
    e.undo();
    assert_eq!(e.text(), "abcd");
    e.select_all();
    e.delete_backward();
    assert_eq!(e.text(), "");
    e.undo();
    assert_eq!(e.text(), "abcd");
}

#[test]
fn typing_replaces_the_selection() {
    let mut e = editor("um dois três");
    e.set_selection(Selection::new(3, 7));
    assert_eq!(e.selected_text(), "dois");
    e.insert("2");
    assert_eq!(e.text(), "um 2 três");
    assert_eq!(e.selection(), Selection::cursor(4));
}

#[test]
fn vertical_moves_keep_the_screen_column() {
    let mut e = at("abcd|ef\nx\n\tyz\nlonga linha");
    e.move_down(false);
    assert_eq!(e.cursor(), Position::new(1, 1));
    e.move_down(false);
    assert_eq!(
        e.cursor(),
        Position::new(2, 1),
        "a tabulação ocupa as colunas 0 a 3"
    );
    e.move_down(false);
    assert_eq!(e.cursor(), Position::new(3, 4));
    e.move_up(false);
    e.move_up(false);
    e.move_up(false);
    assert_eq!(e.cursor(), Position::new(0, 4));
    e.move_up(false);
    assert_eq!(e.cursor(), Position::new(0, 0));
    e.move_document_end(false);
    e.move_down(true);
    assert_eq!(e.selection().head, e.buffer().len_bytes());
}

#[test]
fn wide_characters_land_on_the_nearest_column() {
    let mut e = at("ab|cd\n日本語");
    e.move_down(false);
    assert_eq!(e.cursor(), Position::new(1, 1));
}

#[test]
fn word_and_line_moves() {
    let mut e = at("    let valor = 1;|");
    e.move_word_left(false);
    assert_eq!(e.cursor().column, 17);
    e.move_word_left(false);
    assert_eq!(e.cursor().column, 16);
    e.move_word_left(false);
    e.move_word_left(false);
    assert_eq!(e.cursor().column, 8);
    e.move_line_start(false);
    assert_eq!(e.cursor().column, 4);
    e.move_line_start(false);
    assert_eq!(e.cursor().column, 0);
    e.move_word_right(true);
    assert_eq!(e.selected_text(), "    let");
    e.move_line_end(false);
    assert_eq!(e.cursor().column, 18);
}

#[test]
fn newline_copies_indentation() {
    let mut e = at("    if x {|}");
    e.newline();
    assert_eq!(e.text(), "    if x {\n    }");
    assert_eq!(e.cursor(), Position::new(1, 4));
    let mut plain = TextEditor::<rte_text::RopeStorage>::from_text(
        "  a",
        LineEnding::Lf,
        EditOptions {
            auto_indent: false,
            ..EditOptions::default()
        },
    );
    plain.move_document_end(false);
    plain.newline();
    assert_eq!(plain.text(), "  a\n");
}

#[test]
fn indent_and_outdent_lines() {
    let mut e = editor("a\n\nb\n");
    e.set_selection(Selection::new(0, 4));
    e.indent();
    assert_eq!(
        e.text(),
        "    a\n\n    b\n",
        "linhas vazias ficam como estão"
    );
    e.outdent();
    assert_eq!(e.text(), "a\n\nb\n");
    let mut single = at("|x");
    single.indent();
    assert_eq!(single.text(), "    x");
    assert_eq!(single.cursor().column, 4);
    let mut tabs = TextEditor::<rte_text::RopeStorage>::from_text(
        "\t\tx",
        LineEnding::Lf,
        EditOptions {
            indent_with_tabs: true,
            ..EditOptions::default()
        },
    );
    tabs.outdent();
    assert_eq!(tabs.text(), "\tx");
    tabs.indent();
    assert_eq!(tabs.text(), "\t\tx");
}

#[test]
fn duplicate_and_move_lines() {
    let mut e = at("um\ndo|is\ntrês");
    e.duplicate_lines();
    assert_eq!(e.text(), "um\ndois\ndois\ntrês");
    assert_eq!(e.cursor(), Position::new(2, 2));
    e.move_lines_up();
    e.move_lines_up();
    assert_eq!(e.text(), "dois\num\ndois\ntrês");
    assert_eq!(e.cursor(), Position::new(0, 2));
    e.move_lines_up();
    assert_eq!(e.text(), "dois\num\ndois\ntrês");
    e.move_document_end(false);
    e.move_lines_down();
    assert_eq!(e.text(), "dois\num\ndois\ntrês");
    e.move_document_start(false);
    e.move_lines_down();
    assert_eq!(e.text(), "um\ndois\ndois\ntrês");
    assert_eq!(e.cursor(), Position::new(1, 0));
}

#[test]
fn find_and_replace() {
    let mut e = editor("Ola ola OLA");
    let options = SearchOptions::default();
    assert_eq!(e.find("ola", options, Direction::Forward), Some(0..3));
    assert_eq!(e.find("ola", options, Direction::Forward), Some(4..7));
    assert_eq!(e.find("ola", options, Direction::Backward), Some(0..3));
    assert_eq!(e.find("ola", options, Direction::Backward), Some(8..11));
    assert_eq!(e.replace_all("ola", "oi", options), 3);
    assert_eq!(e.text(), "oi oi oi");
    e.undo();
    assert_eq!(e.text(), "Ola ola OLA");
    assert_eq!(e.find("nada", options, Direction::Forward), None);
}

#[test]
fn save_adjustments_are_undoable_and_keep_line_endings() {
    let mut e = TextEditor::<rte_text::RopeStorage>::from_text(
        "a  \r\nb\t",
        LineEnding::Lf,
        EditOptions::default(),
    );
    e.move_document_end(false);
    let saved = e.prepare_save(SaveOptions {
        trim_trailing_whitespace: true,
        insert_final_newline: true,
    });
    assert_eq!(saved, "a\r\nb\r\n");
    assert_eq!(e.cursor(), Position::new(1, 1));
    e.mark_saved();
    assert!(!e.is_modified());
    e.undo();
    assert!(e.is_modified());
    assert_eq!(e.text(), "a  \nb\t", "um só passo desfaz os ajustes");
    let mut blank = editor("a\n  ");
    assert_eq!(
        blank.prepare_save(SaveOptions {
            trim_trailing_whitespace: true,
            insert_final_newline: true,
        }),
        "a\n"
    );
    let mut only_spaces = editor("   ");
    let saved = only_spaces.prepare_save(SaveOptions {
        trim_trailing_whitespace: true,
        insert_final_newline: true,
    });
    assert_eq!(saved, "");
}

#[test]
fn lone_carriage_returns_become_line_breaks() {
    let mut e = at("a\r|b");
    assert_eq!(e.text(), "a\nb");
    assert_eq!(e.buffer().line_ending(), LineEnding::Cr);
    e.newline();
    assert_eq!(e.buffer().serialize(), "a\r\rb");
}

#[test]
fn searching_with_windows_line_breaks() {
    let mut e = editor("foo\nbar");
    let options = SearchOptions::default();
    assert_eq!(
        e.find("foo\r\nbar", options, Direction::Forward),
        Some(0..7)
    );
    assert_eq!(e.replace_all("foo\r\nbar", "x", options), 1);
}

#[test]
fn pasting_crlf_is_normalized() {
    let mut e = editor("");
    e.insert("x\r\ny");
    assert_eq!(e.text(), "x\ny");
    assert_eq!(e.buffer().len_lines(), 2);
}

#[test]
fn selections_snap_to_graphemes() {
    let mut e = editor("e\u{301}x");
    e.set_selection(Selection::new(2, 99));
    assert_eq!(e.selection(), Selection::new(0, 4));
}

#[test]
fn pasting_is_its_own_undo_step() {
    let mut e = editor("");
    e.insert("a");
    e.insert("b");
    e.paste("cd");
    e.insert("e");
    assert_eq!(e.text(), "abcde");
    e.undo();
    assert_eq!(e.text(), "abcd");
    e.undo();
    assert_eq!(e.text(), "ab");
    e.undo();
    assert_eq!(e.text(), "");
}

#[test]
fn replaces_current_match_then_selects_the_next() {
    let mut editor = editor("ab ab ab");
    let pattern = rte_text::Pattern::literal("ab", SearchOptions::default());
    // Sem seleção que seja resultado, só seleciona o próximo.
    assert!(!editor.replace_current(&pattern, "X"));
    assert_eq!(editor.selection().range(), 0..2);
    assert!(editor.replace_current(&pattern, "X"));
    assert_eq!(editor.text(), "X ab ab");
    assert_eq!(editor.selection().range(), 2..4);
    assert!(editor.replace_current(&pattern, "X"));
    assert_eq!(editor.text(), "X X ab");
    // Cada substituição é um passo de desfazer.
    editor.undo();
    assert_eq!(editor.text(), "X ab ab");
}

#[test]
fn replaces_all_with_regex_groups_in_one_step() {
    let mut editor = editor("a=1\nb=2\n");
    let pattern = rte_text::Pattern::regex(r"(\w)=(\d)", SearchOptions::default()).unwrap();
    assert_eq!(editor.replace_all_pattern(&pattern, "$2=$1"), 2);
    assert_eq!(editor.text(), "1=a\n2=b\n");
    editor.undo();
    assert_eq!(editor.text(), "a=1\nb=2\n");
}

#[test]
fn replace_ranges_is_one_undo_step_and_puts_the_cursor_after_main() {
    let mut e = editor("use a;\nfn f() { x.fo }\n");
    // Troca `fo` por `foo()` e acrescenta um `use` no começo.
    let start = "use a;\nfn f() { x.".len();
    let edits = vec![
        (start..start + 2, "foo()".to_owned()),
        (0..0, "use b;\n".to_owned()),
    ];
    assert!(e.replace_ranges(&edits, 0));
    assert_eq!(e.text(), "use b;\nuse a;\nfn f() { x.foo() }\n");
    assert_eq!(e.selection().head, "use b;\nuse a;\nfn f() { x.foo()".len());
    assert!(e.undo());
    assert_eq!(e.text(), "use a;\nfn f() { x.fo }\n");
}

#[test]
fn replace_ranges_refuses_overlaps_and_bad_ranges() {
    let mut e = editor("ação");
    assert!(!e.replace_ranges(&[(0..3, "x".into()), (2..4, "y".into())], 0));
    assert!(
        !e.replace_ranges(&[(0..2, "x".into())], 0),
        "meio de caractere"
    );
    assert!(!e.replace_ranges(&[(0..99, "x".into())], 0));
    assert!(!e.replace_ranges(&[(0..1, "x".into())], 1));
    assert_eq!(e.text(), "ação");
}
