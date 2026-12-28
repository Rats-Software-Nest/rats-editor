//! Buffer de texto e posições (J.02, J.04 e J.09).

use crate::{
    edit::Change,
    line_ending::{self, LineEnding},
    storage::{RopeStorage, TextStorage},
    unicode::{self, grapheme_width},
};
use std::{collections::VecDeque, ops::Range};
use unicode_segmentation::UnicodeSegmentation;

/// Posição visível ao usuário: linha e coluna, ambas a partir de zero.
///
/// A coluna conta grafemas desde o início da linha, não bytes nem colunas de
/// tela.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Position {
    pub line: usize,
    pub column: usize,
}

impl Position {
    pub const fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

/// Texto de um documento, com o fim de linha original e uma revisão.
///
/// Internamente as linhas terminam em `\n`. O fim de linha do arquivo é
/// detectado ao criar o buffer e reaplicado em [`Buffer::serialize`].
#[derive(Debug, Clone, Default)]
pub struct Buffer<S: TextStorage = RopeStorage> {
    text: S,
    line_ending: LineEnding,
    mixed_line_endings: bool,
    revision: u64,
    /// Revisão e primeiro byte de cada alteração recente, para quem guarda
    /// trabalho derivado do texto (realce) saber até onde ele continua válido.
    changes: VecDeque<(u64, usize)>,
}

/// Alterações recentes lembradas por [`Buffer::first_change_since`].
pub const CHANGE_LOG: usize = 256;

impl<S: TextStorage> Buffer<S> {
    /// Buffer vazio com o fim de linha dado, usado em documentos novos.
    pub fn new(line_ending: LineEnding) -> Self {
        Self {
            text: S::default(),
            line_ending,
            mixed_line_endings: false,
            revision: 0,
            changes: VecDeque::new(),
        }
    }

    /// Buffer com o conteúdo de um arquivo.
    ///
    /// O fim de linha mais frequente vira o do buffer; sem linhas, vale
    /// `fallback` (a configuração `text.line-ending`). Todas as quebras,
    /// inclusive `\r` sozinho, viram `\n` internamente.
    pub fn from_text(text: &str, fallback: LineEnding) -> Self {
        let detected = line_ending::detect(text, fallback);
        Self {
            text: S::from_text(&line_ending::normalize(text)),
            line_ending: detected.line_ending,
            mixed_line_endings: detected.mixed,
            revision: 0,
            changes: VecDeque::new(),
        }
    }

    /// Fim de linha usado ao salvar.
    pub fn line_ending(&self) -> LineEnding {
        self.line_ending
    }

    /// Troca o fim de linha usado ao salvar.
    pub fn set_line_ending(&mut self, line_ending: LineEnding) {
        if self.line_ending != line_ending {
            self.line_ending = line_ending;
            self.mixed_line_endings = false;
            self.revision += 1;
            // O conteúdo não muda: nenhum byte do texto foi alterado.
            self.log_change(usize::MAX);
        }
    }

    /// O arquivo original misturava tipos de fim de linha; ao salvar, todos
    /// viram [`Buffer::line_ending`].
    pub fn had_mixed_line_endings(&self) -> bool {
        self.mixed_line_endings
    }

    /// Número que muda a cada alteração do conteúdo ou do fim de linha.
    ///
    /// Desfazer gera uma revisão nova; para saber se o texto voltou ao estado
    /// salvo, compare o conteúdo ou use o histórico do editor.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Texto com linhas terminadas em `\n`.
    pub fn text(&self) -> String {
        self.text.text()
    }

    /// Texto pronto para gravar, com o fim de linha do buffer.
    pub fn serialize(&self) -> String {
        line_ending::apply(&self.text(), self.line_ending)
    }

    pub fn storage(&self) -> &S {
        &self.text
    }

    pub fn len_bytes(&self) -> usize {
        self.text.len_bytes()
    }

    pub fn is_empty(&self) -> bool {
        self.len_bytes() == 0
    }

    pub fn len_lines(&self) -> usize {
        self.text.len_lines()
    }

    /// Bytes da linha, sem o `\n`. Linhas além da última são presas à última.
    pub fn line_range(&self, line: usize) -> Range<usize> {
        let line = line.min(self.len_lines() - 1);
        let start = self.text.line_to_byte(line);
        let end = if line + 1 < self.len_lines() {
            self.text.line_to_byte(line + 1) - 1
        } else {
            self.len_bytes()
        };
        start..end
    }

    /// Texto da linha, sem o `\n`.
    pub fn line(&self, line: usize) -> String {
        self.text.slice(self.line_range(line))
    }

    /// Copia um intervalo de bytes.
    pub fn slice(&self, range: Range<usize>) -> String {
        self.text.slice(range)
    }

    /// Maior fronteira de caractere que não passa do byte nem do fim do texto.
    pub fn floor_char_boundary(&self, byte: usize) -> usize {
        let mut byte = byte.min(self.len_bytes());
        while !self.text.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }

    /// Linha que contém o byte.
    pub fn byte_to_line(&self, byte: usize) -> usize {
        self.text.byte_to_line(byte.min(self.len_bytes()))
    }

    /// Posição do byte. Bytes no meio de um grafema contam o grafema inteiro
    /// antes deles.
    pub fn position_of(&self, byte: usize) -> Position {
        let byte = self.floor_char_boundary(byte);
        let line = self.byte_to_line(byte);
        let range = self.line_range(line);
        let text = self.text.slice(range.start..byte.min(range.end));
        Position::new(line, text.graphemes(true).count())
    }

    /// Byte da posição. Colunas além do fim da linha param no fim dela, e
    /// linhas além da última param na última.
    pub fn byte_of(&self, position: Position) -> usize {
        let range = self.line_range(position.line);
        let text = self.text.slice(range.clone());
        text.grapheme_indices(true)
            .nth(position.column)
            .map_or(range.end, |(offset, _)| range.start + offset)
    }

    /// Coluna de tela do byte, com tabulações expandidas.
    pub fn visual_column(&self, byte: usize, tab_width: usize) -> usize {
        let byte = self.floor_char_boundary(byte);
        let range = self.line_range(self.byte_to_line(byte));
        let text = self.text.slice(range.start..byte.min(range.end));
        unicode::display_width(&text, tab_width)
    }

    /// Byte da linha mais próximo da coluna de tela, sem passar dela.
    ///
    /// Um grafema largo que cruza a coluna fica depois dela.
    pub fn byte_at_visual_column(&self, line: usize, column: usize, tab_width: usize) -> usize {
        let range = self.line_range(line);
        let text = self.text.slice(range.clone());
        let mut width = 0;
        for (offset, grapheme) in text.grapheme_indices(true) {
            let next = width + grapheme_width(grapheme, width, tab_width);
            if next > column {
                return range.start + offset;
            }
            width = next;
        }
        range.end
    }

    /// Aplica uma alteração. O editor já entrega o texto inserido sem `\r`.
    pub(crate) fn apply(&mut self, change: &Change) {
        let end = change.start + change.removed.len();
        debug_assert_eq!(self.text.slice(change.start..end), change.removed);
        if !change.removed.is_empty() {
            self.text.remove(change.start..end);
        }
        if !change.inserted.is_empty() {
            self.text.insert(change.start, &change.inserted);
        }
        self.revision += 1;
        self.log_change(change.start);
    }

    fn log_change(&mut self, start: usize) {
        if self.changes.len() == CHANGE_LOG {
            self.changes.pop_front();
        }
        self.changes.push_back((self.revision, start));
    }

    /// Menor byte alterado depois da revisão `revision`: todo o texto antes
    /// dele continua igual. `Some(None)` quando nada mudou; `None` quando não
    /// dá para saber (revisão de outro buffer ou mais antiga que o registro).
    pub fn first_change_since(&self, revision: u64) -> Option<Option<usize>> {
        if revision == self.revision {
            return Some(None);
        }
        if revision > self.revision {
            return None;
        }
        let oldest = self.changes.front().map_or(u64::MAX, |(rev, _)| *rev);
        if oldest > revision + 1 {
            return None;
        }
        Some(
            self.changes
                .iter()
                .filter(|(rev, _)| *rev > revision)
                .map(|(_, start)| *start)
                .min(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_the_first_changed_byte() {
        let mut buffer: Buffer = Buffer::from_text("abc\ndef\n", LineEnding::Lf);
        let start = buffer.revision();
        assert_eq!(buffer.first_change_since(start), Some(None));
        buffer.apply(&Change::insert(5, "x"));
        buffer.apply(&Change::insert(1, "y"));
        assert_eq!(buffer.first_change_since(start), Some(Some(1)));
        assert_eq!(buffer.first_change_since(start + 1), Some(Some(1)));
        buffer.set_line_ending(LineEnding::CrLf);
        assert_eq!(buffer.first_change_since(start + 2), Some(Some(usize::MAX)));
        // Revisões de outro buffer ou fora do registro: não dá para saber.
        assert_eq!(buffer.first_change_since(start + 10), None);
        for _ in 0..CHANGE_LOG {
            buffer.apply(&Change::insert(0, "z"));
        }
        assert_eq!(buffer.first_change_since(start), None);
    }

    type B = Buffer;

    #[test]
    fn keeps_original_line_ending_for_saving() {
        let buffer = B::from_text("a\r\nb\r\n", LineEnding::Lf);
        assert_eq!(buffer.text(), "a\nb\n");
        assert_eq!(buffer.line_ending(), LineEnding::CrLf);
        assert_eq!(buffer.serialize(), "a\r\nb\r\n");
        assert_eq!(B::new(LineEnding::CrLf).line_ending(), LineEnding::CrLf);
    }

    #[test]
    fn converts_positions_by_grapheme() {
        let buffer = B::from_text("ab\ne\u{301}x\n", LineEnding::Lf);
        assert_eq!(buffer.len_lines(), 3);
        assert_eq!(buffer.line(1), "e\u{301}x");
        assert_eq!(buffer.position_of(6), Position::new(1, 1));
        assert_eq!(buffer.byte_of(Position::new(1, 1)), 6);
        assert_eq!(buffer.byte_of(Position::new(1, 9)), 7);
        assert_eq!(buffer.byte_of(Position::new(9, 0)), 8);
        assert_eq!(buffer.line_range(2), 8..8);
        assert_eq!(
            buffer.position_of(5),
            Position::new(1, 1),
            "meio do acento combinante"
        );
        assert_eq!(buffer.visual_column(5, 4), 1);
    }

    #[test]
    fn maps_screen_columns_with_tabs_and_wide_text() {
        let buffer = B::from_text("\tx\n日本語", LineEnding::Lf);
        assert_eq!(buffer.visual_column(1, 4), 4);
        assert_eq!(buffer.byte_at_visual_column(0, 2, 4), 0);
        assert_eq!(buffer.byte_at_visual_column(0, 4, 4), 1);
        assert_eq!(buffer.byte_at_visual_column(1, 3, 4), 6);
        assert_eq!(buffer.byte_at_visual_column(1, 40, 4), 12);
    }
}
