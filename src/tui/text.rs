//! Linhas do texto como células de terminal (K.04).

use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// Caractere mostrado no lugar de controles e marcas de direção do texto, que
/// poderiam esconder ou reordenar o conteúdo na tela.
pub const HIDDEN: char = '·';

/// Uma célula da linha: o texto exibido, a coluna onde começa e o byte do
/// grafema na linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cell {
    pub byte: usize,
    pub column: usize,
    pub text: String,
    pub width: usize,
}

/// Converte uma linha (sem o fim de linha) em células, expandindo tabulações
/// até a próxima parada e trocando controles por [`HIDDEN`].
pub fn cells(line: &str, tab_width: usize) -> Vec<Cell> {
    let tab_width = tab_width.max(1);
    let mut column = 0;
    let mut cells = Vec::new();
    for (byte, grapheme) in line.grapheme_indices(true) {
        let (text, width) = if grapheme == "\t" {
            let width = tab_width - column % tab_width;
            (" ".repeat(width), width)
        } else if grapheme.chars().any(is_hidden) {
            (HIDDEN.to_string(), 1)
        } else {
            (grapheme.to_owned(), grapheme.width().max(1))
        };
        cells.push(Cell {
            byte,
            column,
            text,
            width,
        });
        column += width;
    }
    cells
}

/// Controles e marcas de formatação bidirecional (o ataque "Trojan Source").
pub fn is_hidden(ch: char) -> bool {
    ch.is_control()
        || matches!(ch, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

/// Remove o fim de linha (`\n`, `\r\n` ou `\r`).
pub fn strip_line_ending(line: &str) -> &str {
    line.strip_suffix("\r\n")
        .or_else(|| line.strip_suffix('\n'))
        .or_else(|| line.strip_suffix('\r'))
        .unwrap_or(line)
}

/// Troca controles e marcas de direção por [`HIDDEN`].
pub fn sanitize(text: &str) -> std::borrow::Cow<'_, str> {
    if text.chars().any(is_hidden) {
        text.chars()
            .map(|c| if is_hidden(c) { HIDDEN } else { c })
            .collect::<String>()
            .into()
    } else {
        text.into()
    }
}

/// Primeira linha visível para que `cursor` caiba em `height` linhas,
/// partindo de `top`.
pub fn follow(top: usize, cursor: usize, height: usize) -> usize {
    let height = height.max(1);
    if cursor < top {
        cursor
    } else if cursor >= top + height {
        cursor + 1 - height
    } else {
        top
    }
}

/// Final de `text` que cabe em `width` colunas (consultas longas mostram o
/// trecho onde se digita).
pub fn tail(text: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;
    let mut used = 0;
    let mut start = text.len();
    for (index, ch) in text.char_indices().rev() {
        used += ch.width().unwrap_or(0);
        if used > width {
            break;
        }
        start = index;
    }
    text[start..].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_tabs_and_hides_controls() {
        let cells = cells("a\tb\u{202E}c", 4);
        let text: String = cells.iter().map(|c| c.text.as_str()).collect();
        assert_eq!(text, "a   b·c");
        assert_eq!(cells[2].column, 4);
    }

    #[test]
    fn measures_wide_graphemes() {
        let cells = cells("日本🇧🇷e\u{301}", 4);
        assert_eq!(
            cells.iter().map(|c| c.width).collect::<Vec<_>>(),
            [2, 2, 2, 1]
        );
    }

    #[test]
    fn follows_the_cursor() {
        assert_eq!(follow(10, 5, 20), 5);
        assert_eq!(follow(0, 25, 20), 6);
        assert_eq!(follow(3, 10, 20), 3);
    }

    #[test]
    fn tail_keeps_the_end_that_fits() {
        assert_eq!(tail("abcdef", 3), "def");
        assert_eq!(tail("ab漢", 3), "b漢");
        assert_eq!(tail("ab", 5), "ab");
    }
}
