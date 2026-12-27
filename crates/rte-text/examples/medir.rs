//! Medições de desempenho do motor de texto (J.11).
//!
//! Rode com `cargo run --release -p rte-text --example medir`. Os números
//! dependem da máquina; servem para comparar mudanças e achar regressões.

use rte_text::{EditOptions, LineEnding, SaveOptions, SearchOptions, Selection, TextEditor};
use std::time::{Duration, Instant};

const LINE: &str = "    let valor_çõ = calcular(entrada, \"texto 👍🏽\"); // comentário\n";

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let start = Instant::now();
    let value = f();
    (value, start.elapsed())
}

fn measure(megabytes: usize) {
    let text = LINE.repeat(megabytes * 1024 * 1024 / LINE.len());
    let (mut editor, open) = timed(|| {
        TextEditor::<rte_text::RopeStorage>::from_text(
            &text,
            LineEnding::Lf,
            EditOptions::default(),
        )
    });
    let middle = editor
        .buffer()
        .line_range(editor.buffer().len_lines() / 2)
        .start;
    editor.set_selection(Selection::cursor(middle));

    let ((), typing) = timed(|| {
        for _ in 0..1_000 {
            editor.insert("x");
        }
    });
    let ((), moving) = timed(|| {
        for _ in 0..1_000 {
            editor.move_down(false);
        }
    });
    let (undone, undo) = timed(|| {
        let mut steps = 0;
        while editor.undo() {
            steps += 1;
        }
        steps
    });
    let (found, search) = timed(|| {
        rte_text::search::find_all(&editor.text(), "calcular", SearchOptions::default()).len()
    });
    let (saved, save) = timed(|| editor.prepare_save(SaveOptions::default()).len());

    println!(
        "{megabytes:>3} MB | abrir {:>8.1?} | 1000 teclas {:>8.1?} ({:>6.1?}/tecla) | 1000 linhas abaixo {:>8.1?} | desfazer ({undone} passo) {:>8.1?} | buscar ({found}) {:>8.1?} | serializar ({saved} bytes) {:>8.1?}",
        open,
        typing,
        typing / 1_000,
        moving,
        undo,
        search,
        save,
    );
}

fn main() {
    for megabytes in [1, 50] {
        measure(megabytes);
    }
}
