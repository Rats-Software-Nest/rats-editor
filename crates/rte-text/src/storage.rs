//! Armazenamento do texto (J.02).
//!
//! O motor usa o texto por meio de [`TextStorage`], para que a estrutura possa
//! ser trocada sem mexer no resto. A implementação padrão é [`RopeStorage`],
//! sobre a `ropey` 1.6; [`StringStorage`] guarda tudo em uma `String` e serve
//! de referência nos testes.
//!
//! Todas as posições são deslocamentos em bytes UTF-8. Linhas são separadas só
//! por `\n`: o [`Buffer`](crate::Buffer) converte `\r\n` ao carregar e ao
//! inserir, e restaura o fim de linha original ao salvar.

use ropey::Rope;
use std::{fmt, ops::Range};

/// Estrutura que guarda o texto de um buffer.
///
/// As posições recebidas precisam estar em fronteiras de caractere; os métodos
/// entram em pânico se não estiverem, como os de `str`.
pub trait TextStorage: Clone + Default + fmt::Debug {
    /// Cria o armazenamento com o texto dado, sem conversões.
    fn from_text(text: &str) -> Self;
    /// Tamanho em bytes.
    fn len_bytes(&self) -> usize;
    /// Número de linhas. Um texto vazio tem uma linha, e um `\n` final abre uma
    /// linha vazia depois dele.
    fn len_lines(&self) -> usize;
    /// Byte onde começa a linha. `line == len_lines()` devolve `len_bytes()`.
    fn line_to_byte(&self, line: usize) -> usize;
    /// Linha que contém o byte. `len_bytes()` pertence à última linha.
    fn byte_to_line(&self, byte: usize) -> usize;
    /// Insere o texto no byte dado.
    fn insert(&mut self, byte: usize, text: &str);
    /// Remove o intervalo de bytes.
    fn remove(&mut self, range: Range<usize>);
    /// Copia o intervalo de bytes.
    fn slice(&self, range: Range<usize>) -> String;
    /// Pedaço contínuo de texto que contém o byte, e o byte onde ele começa.
    ///
    /// Em uma fronteira entre pedaços devolve o que começa ali; em
    /// `len_bytes()` devolve o último pedaço.
    fn chunk_at(&self, byte: usize) -> (&str, usize);
    /// Indica se o byte é uma fronteira de caractere.
    fn is_char_boundary(&self, byte: usize) -> bool {
        if byte > self.len_bytes() {
            return false;
        }
        let (chunk, start) = self.chunk_at(byte);
        chunk.is_char_boundary(byte - start)
    }
    /// Copia o texto inteiro.
    fn text(&self) -> String {
        self.slice(0..self.len_bytes())
    }
}

/// Armazenamento em uma rope (`ropey` 1.6), com custo logarítmico por edição.
#[derive(Clone, Default)]
pub struct RopeStorage(Rope);

impl fmt::Debug for RopeStorage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RopeStorage")
            .field("bytes", &self.0.len_bytes())
            .field("lines", &self.0.len_lines())
            .finish()
    }
}

impl TextStorage for RopeStorage {
    fn from_text(text: &str) -> Self {
        Self(Rope::from_str(text))
    }

    fn len_bytes(&self) -> usize {
        self.0.len_bytes()
    }

    fn len_lines(&self) -> usize {
        self.0.len_lines()
    }

    fn line_to_byte(&self, line: usize) -> usize {
        self.0.line_to_byte(line)
    }

    fn byte_to_line(&self, byte: usize) -> usize {
        self.0.byte_to_line(byte)
    }

    fn insert(&mut self, byte: usize, text: &str) {
        assert!(self.is_char_boundary(byte), "inserção fora de fronteira");
        let char_index = self.0.byte_to_char(byte);
        self.0.insert(char_index, text);
    }

    fn remove(&mut self, range: Range<usize>) {
        assert!(
            range.start <= range.end
                && self.is_char_boundary(range.start)
                && self.is_char_boundary(range.end),
            "remoção fora de fronteira"
        );
        let start = self.0.byte_to_char(range.start);
        let end = self.0.byte_to_char(range.end);
        self.0.remove(start..end);
    }

    fn slice(&self, range: Range<usize>) -> String {
        self.0.byte_slice(range).to_string()
    }

    fn chunk_at(&self, byte: usize) -> (&str, usize) {
        let (chunk, start, _, _) = self.0.chunk_at_byte(byte);
        (chunk, start)
    }
}

/// Armazenamento em uma única `String`, simples e com edições lineares.
#[derive(Clone, Default, Debug)]
pub struct StringStorage(String);

impl TextStorage for StringStorage {
    fn from_text(text: &str) -> Self {
        Self(text.to_owned())
    }

    fn len_bytes(&self) -> usize {
        self.0.len()
    }

    fn len_lines(&self) -> usize {
        self.0.bytes().filter(|&b| b == b'\n').count() + 1
    }

    fn line_to_byte(&self, line: usize) -> usize {
        if line == 0 {
            return 0;
        }
        let mut seen = 0;
        for (index, byte) in self.0.bytes().enumerate() {
            if byte == b'\n' {
                seen += 1;
                if seen == line {
                    return index + 1;
                }
            }
        }
        assert!(line == seen + 1, "linha {line} fora do texto");
        self.0.len()
    }

    fn byte_to_line(&self, byte: usize) -> usize {
        self.0.as_bytes()[..byte]
            .iter()
            .filter(|&&b| b == b'\n')
            .count()
    }

    fn insert(&mut self, byte: usize, text: &str) {
        self.0.insert_str(byte, text);
    }

    fn remove(&mut self, range: Range<usize>) {
        self.0.replace_range(range, "");
    }

    fn slice(&self, range: Range<usize>) -> String {
        self.0[range].to_owned()
    }

    fn chunk_at(&self, _byte: usize) -> (&str, usize) {
        (&self.0, 0)
    }

    fn text(&self) -> String {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check<S: TextStorage>() {
        let mut text = S::from_text("ab\ncd\n");
        assert_eq!(text.len_lines(), 3);
        assert_eq!(text.line_to_byte(1), 3);
        assert_eq!(text.line_to_byte(2), 6);
        assert_eq!(text.line_to_byte(3), 6);
        assert_eq!(text.byte_to_line(6), 2);
        text.insert(3, "é\n");
        assert_eq!(text.text(), "ab\né\ncd\n");
        assert!(!text.is_char_boundary(4));
        text.remove(0..3);
        assert_eq!(text.slice(0..2), "é");
        assert_eq!(S::default().len_lines(), 1);
    }

    #[test]
    fn rope_and_string_agree_on_lines_and_edits() {
        check::<RopeStorage>();
        check::<StringStorage>();
    }

    #[test]
    fn rope_ignores_carriage_return_and_unicode_breaks_as_lines() {
        let text = RopeStorage::from_text("a\rb\u{2028}c\u{85}d");
        assert_eq!(text.len_lines(), 1);
    }
}
