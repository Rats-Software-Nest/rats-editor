//! Grafemas e largura de exibição (J.03).
//!
//! O cursor anda por grafemas, o que o usuário vê como um caractere: `é`
//! decomposto (`e` + acento combinante), uma bandeira ou um emoji com
//! modificadores contam como um passo só. A largura em colunas usa a
//! `unicode-width`, a mesma do rats-widgets, e a tabulação avança até a
//! próxima parada.

use crate::storage::TextStorage;
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete, UnicodeSegmentation};
use unicode_width::UnicodeWidthStr;

/// Maior fronteira de caractere que não passa do byte.
fn floor_char_boundary<S: TextStorage>(text: &S, byte: usize) -> usize {
    let mut byte = byte.min(text.len_bytes());
    while !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
}

/// Próxima fronteira de grafema depois do byte, ou o fim do texto.
pub fn next_grapheme_boundary<S: TextStorage>(text: &S, byte: usize) -> usize {
    let len = text.len_bytes();
    if byte >= len {
        return len;
    }
    let byte = floor_char_boundary(text, byte);
    let mut cursor = GraphemeCursor::new(byte, len, true);
    let (mut chunk, mut start) = text.chunk_at(byte);
    loop {
        match cursor.next_boundary(chunk, start) {
            Ok(Some(next)) => return next,
            Ok(None) => return len,
            Err(GraphemeIncomplete::NextChunk) => {
                (chunk, start) = text.chunk_at(start + chunk.len());
            }
            Err(GraphemeIncomplete::PreContext(end)) => {
                let (context, context_start) = text.chunk_at(end - 1);
                cursor.provide_context(&context[..end - context_start], context_start);
            }
            Err(error) => unreachable!("segmentação de grafemas: {error:?}"),
        }
    }
}

/// Fronteira de grafema anterior ao byte, ou o início do texto.
pub fn prev_grapheme_boundary<S: TextStorage>(text: &S, byte: usize) -> usize {
    if byte == 0 {
        return 0;
    }
    let len = text.len_bytes();
    let byte = floor_char_boundary(text, byte);
    if byte == 0 {
        return 0;
    }
    let mut cursor = GraphemeCursor::new(byte, len, true);
    let (mut chunk, mut start) = text.chunk_at(byte);
    if start == byte {
        (chunk, start) = text.chunk_at(byte - 1);
    }
    loop {
        match cursor.prev_boundary(chunk, start) {
            Ok(Some(previous)) => return previous,
            Ok(None) => return 0,
            Err(GraphemeIncomplete::PrevChunk) => {
                (chunk, start) = text.chunk_at(start - 1);
            }
            Err(GraphemeIncomplete::PreContext(end)) => {
                let (context, context_start) = text.chunk_at(end - 1);
                cursor.provide_context(&context[..end - context_start], context_start);
            }
            Err(error) => unreachable!("segmentação de grafemas: {error:?}"),
        }
    }
}

/// Indica se o byte é uma fronteira de grafema.
pub fn is_grapheme_boundary<S: TextStorage>(text: &S, byte: usize) -> bool {
    let len = text.len_bytes();
    if byte == 0 || byte == len {
        return true;
    }
    if byte > len || !text.is_char_boundary(byte) {
        return false;
    }
    let mut cursor = GraphemeCursor::new(byte, len, true);
    let (chunk, start) = text.chunk_at(byte);
    let (mut chunk, mut start) = if start == byte {
        text.chunk_at(byte - 1)
    } else {
        (chunk, start)
    };
    loop {
        match cursor.is_boundary(chunk, start) {
            Ok(boundary) => return boundary,
            Err(GraphemeIncomplete::PreContext(end)) => {
                let (context, context_start) = text.chunk_at(end - 1);
                cursor.provide_context(&context[..end - context_start], context_start);
            }
            Err(GraphemeIncomplete::NextChunk) => {
                (chunk, start) = text.chunk_at(start + chunk.len());
            }
            Err(error) => unreachable!("segmentação de grafemas: {error:?}"),
        }
    }
}

/// Indica se o byte é uma fronteira de grafema dentro de um `&str`.
pub fn is_grapheme_boundary_str(text: &str, byte: usize) -> bool {
    if byte == 0 || byte == text.len() {
        return true;
    }
    if !text.is_char_boundary(byte) {
        return false;
    }
    GraphemeCursor::new(byte, text.len(), true)
        .is_boundary(text, 0)
        .unwrap_or(false)
}

/// Colunas ocupadas por um grafema que começa na coluna `column`.
///
/// A tabulação ocupa o espaço até a próxima parada múltipla de `tab_width`.
/// Caracteres de controle ocupam zero colunas: o frontend decide como mostrá-los.
pub fn grapheme_width(grapheme: &str, column: usize, tab_width: usize) -> usize {
    if grapheme == "\t" {
        let tab_width = tab_width.max(1);
        tab_width - column % tab_width
    } else {
        grapheme.width()
    }
}

/// Largura de exibição de um trecho que começa na coluna 0.
pub fn display_width(text: &str, tab_width: usize) -> usize {
    text.graphemes(true).fold(0, |column, grapheme| {
        column + grapheme_width(grapheme, column, tab_width)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::{RopeStorage, StringStorage};

    const SAMPLE: &str = "e\u{301}a👍🏽b🇧🇷\n";

    fn boundaries<S: TextStorage>() -> Vec<usize> {
        let text = S::from_text(SAMPLE);
        let mut out = vec![0];
        let mut at = 0;
        while at < text.len_bytes() {
            at = next_grapheme_boundary(&text, at);
            out.push(at);
        }
        out
    }

    #[test]
    fn walks_by_grapheme_in_both_directions() {
        let forward = boundaries::<RopeStorage>();
        assert_eq!(forward, boundaries::<StringStorage>());
        assert_eq!(forward.len(), 7);
        let text = RopeStorage::from_text(SAMPLE);
        let mut back = vec![text.len_bytes()];
        let mut at = text.len_bytes();
        while at > 0 {
            at = prev_grapheme_boundary(&text, at);
            back.push(at);
        }
        back.reverse();
        assert_eq!(back, forward);
        for byte in 0..=text.len_bytes() {
            assert_eq!(is_grapheme_boundary(&text, byte), forward.contains(&byte));
            assert_eq!(
                is_grapheme_boundary_str(SAMPLE, byte),
                forward.contains(&byte)
            );
        }
    }

    #[test]
    fn crosses_rope_chunks() {
        let long = "a\u{301}".repeat(4_000);
        let text = RopeStorage::from_text(&long);
        let mut at = 0;
        let mut steps = 0;
        while at < text.len_bytes() {
            let next = next_grapheme_boundary(&text, at);
            assert_eq!(next - at, 3);
            assert_eq!(prev_grapheme_boundary(&text, next), at);
            at = next;
            steps += 1;
        }
        assert_eq!(steps, 4_000);
    }

    #[test]
    fn measures_wide_characters_and_tabs() {
        assert_eq!(display_width("ab", 4), 2);
        assert_eq!(display_width("日本", 4), 4);
        assert_eq!(display_width("a\tb", 4), 5);
        assert_eq!(display_width("abcd\t", 4), 8);
        assert_eq!(display_width("e\u{301}", 4), 1);
        assert_eq!(grapheme_width("\t", 3, 8), 5);
    }
}
