//! Cursor e seleção (J.05).

use std::ops::Range;

/// Seleção entre `anchor`, onde ela começou, e `head`, onde está o cursor.
///
/// Sem seleção, `anchor == head`. Os dois são bytes em fronteiras de grafema.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Selection {
    pub anchor: usize,
    pub head: usize,
}

impl Selection {
    /// Cursor sem seleção.
    pub const fn cursor(byte: usize) -> Self {
        Self {
            anchor: byte,
            head: byte,
        }
    }

    pub const fn new(anchor: usize, head: usize) -> Self {
        Self { anchor, head }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Bytes selecionados, em ordem crescente.
    pub fn range(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Move o cursor; com `extend`, mantém a âncora e estende a seleção.
    pub fn moved(self, head: usize, extend: bool) -> Self {
        if extend {
            Self::new(self.anchor, head)
        } else {
            Self::cursor(head)
        }
    }

    /// Aplica uma função às duas pontas.
    pub fn map(self, f: impl Fn(usize) -> usize) -> Self {
        Self::new(f(self.anchor), f(self.head))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_range_and_extends() {
        let selection = Selection::new(8, 3);
        assert_eq!(selection.range(), 3..8);
        assert!(!selection.is_empty());
        assert_eq!(selection.moved(5, true), Selection::new(8, 5));
        assert_eq!(selection.moved(5, false), Selection::cursor(5));
    }
}
