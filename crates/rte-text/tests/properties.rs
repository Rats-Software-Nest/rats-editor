//! Propriedades do motor de texto, verificadas com entradas aleatórias (J.12).

use proptest::prelude::*;
use rte_text::{
    Buffer, EditOptions, LineEnding, RopeStorage, Selection, StringStorage, TextEditor,
    TextStorage,
    unicode::{is_grapheme_boundary, next_grapheme_boundary},
};

/// Pedaços que exercitam grafemas compostos, larguras e direções diferentes.
fn piece() -> impl Strategy<Value = &'static str> {
    prop::sample::select(vec![
        "a",
        "Z",
        " ",
        "\t",
        "\n",
        "\r\n",
        "é",
        "e\u{301}",
        "日",
        "👍🏽",
        "🇧🇷",
        "👨‍👩‍👧",
        "ש",
        "ل",
        "\u{200F}",
        ".",
        "_",
    ])
}

fn text() -> impl Strategy<Value = String> {
    prop::collection::vec(piece(), 0..40).prop_map(|pieces| pieces.concat())
}

#[derive(Debug, Clone)]
enum Op {
    Insert(&'static str),
    Newline,
    Backspace,
    Delete,
    Left(bool),
    Right(bool),
    Up(bool),
    Down(bool),
    WordLeft(bool),
    WordRight(bool),
    LineStart(bool),
    LineEnd(bool),
    Indent,
    Outdent,
    Duplicate,
    LinesUp,
    LinesDown,
    Select(usize, usize),
    Undo,
    Redo,
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => piece().prop_map(Op::Insert),
        1 => Just(Op::Newline),
        2 => Just(Op::Backspace),
        1 => Just(Op::Delete),
        2 => any::<bool>().prop_map(Op::Left),
        2 => any::<bool>().prop_map(Op::Right),
        1 => any::<bool>().prop_map(Op::Up),
        1 => any::<bool>().prop_map(Op::Down),
        1 => any::<bool>().prop_map(Op::WordLeft),
        1 => any::<bool>().prop_map(Op::WordRight),
        1 => any::<bool>().prop_map(Op::LineStart),
        1 => any::<bool>().prop_map(Op::LineEnd),
        1 => Just(Op::Indent),
        1 => Just(Op::Outdent),
        1 => Just(Op::Duplicate),
        1 => Just(Op::LinesUp),
        1 => Just(Op::LinesDown),
        1 => (0usize..200, 0usize..200).prop_map(|(a, b)| Op::Select(a, b)),
        1 => Just(Op::Undo),
        1 => Just(Op::Redo),
    ]
}

fn run<S: TextStorage>(editor: &mut TextEditor<S>, op: &Op) {
    match *op {
        Op::Insert(text) => editor.insert(text),
        Op::Newline => editor.newline(),
        Op::Backspace => editor.delete_backward(),
        Op::Delete => editor.delete_forward(),
        Op::Left(extend) => editor.move_left(extend),
        Op::Right(extend) => editor.move_right(extend),
        Op::Up(extend) => editor.move_up(extend),
        Op::Down(extend) => editor.move_down(extend),
        Op::WordLeft(extend) => editor.move_word_left(extend),
        Op::WordRight(extend) => editor.move_word_right(extend),
        Op::LineStart(extend) => editor.move_line_start(extend),
        Op::LineEnd(extend) => editor.move_line_end(extend),
        Op::Indent => editor.indent(),
        Op::Outdent => editor.outdent(),
        Op::Duplicate => editor.duplicate_lines(),
        Op::LinesUp => editor.move_lines_up(),
        Op::LinesDown => editor.move_lines_down(),
        Op::Select(anchor, head) => editor.set_selection(Selection::new(anchor, head)),
        Op::Undo => {
            editor.undo();
        }
        Op::Redo => {
            editor.redo();
        }
    }
}

fn on_boundary<S: TextStorage>(editor: &TextEditor<S>) -> bool {
    let text = editor.buffer().storage();
    let selection = editor.selection();
    is_grapheme_boundary(text, selection.anchor) && is_grapheme_boundary(text, selection.head)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn undoing_everything_restores_the_original(initial in text(), ops in prop::collection::vec(op(), 0..60)) {
        let mut editor: TextEditor = TextEditor::from_text(&initial, LineEnding::Lf, EditOptions::default());
        let original = editor.text();
        for op in &ops {
            run(&mut editor, op);
            prop_assert!(on_boundary(&editor), "seleção fora de fronteira depois de {op:?}");
        }
        // Refazer tudo leva ao fim da pilha, que pode estar além do estado atual
        // se a sequência terminou com desfazer.
        let mut forward = editor.clone();
        while forward.redo() {}
        let newest = forward.text();
        while editor.undo() {}
        prop_assert_eq!(editor.text(), original);
        prop_assert!(!editor.is_modified());
        while editor.redo() {}
        prop_assert_eq!(editor.text(), newest);
    }

    #[test]
    fn rope_and_string_storage_behave_the_same(initial in text(), ops in prop::collection::vec(op(), 0..60)) {
        let mut rope = TextEditor::<RopeStorage>::from_text(&initial, LineEnding::Lf, EditOptions::default());
        let mut string = TextEditor::<StringStorage>::from_text(&initial, LineEnding::Lf, EditOptions::default());
        for op in &ops {
            run(&mut rope, op);
            run(&mut string, op);
            prop_assert_eq!(rope.text(), string.text());
            prop_assert_eq!(rope.selection(), string.selection());
        }
    }

    #[test]
    fn positions_round_trip_on_grapheme_boundaries(initial in text()) {
        let buffer: Buffer = Buffer::from_text(&initial, LineEnding::Lf);
        let text = buffer.storage();
        let mut byte = 0;
        loop {
            prop_assert_eq!(buffer.byte_of(buffer.position_of(byte)), byte);
            if byte == text.len_bytes() {
                break;
            }
            byte = next_grapheme_boundary(text, byte);
        }
    }

    #[test]
    fn serialize_restores_uniform_line_endings(lines in prop::collection::vec("[a-z é]{0,8}", 1..8), crlf in any::<bool>()) {
        let ending = if crlf { "\r\n" } else { "\n" };
        let original = lines.join(ending);
        let buffer: Buffer = Buffer::from_text(&original, LineEnding::Lf);
        prop_assert_eq!(buffer.serialize(), original);
    }
}
