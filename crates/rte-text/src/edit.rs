//! Alterações e transações (J.06).
//!
//! Toda edição vira uma [`Transaction`]: uma lista de [`Change`] aplicadas em
//! ordem. Cada alteração guarda o texto removido, então a transação inversa sai
//! sem consultar o buffer. É esse inverso que liga o motor ao contrato de
//! histórico da Frente D, em que cada comando reversível guarda o comando que o
//! desfaz.

use crate::{buffer::Buffer, storage::TextStorage};

/// Troca de `removed` por `inserted` a partir do byte `start`.
///
/// `start` vale para o texto como ele está quando a alteração é aplicada, ou
/// seja, depois das alterações anteriores da mesma transação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub start: usize,
    pub removed: String,
    pub inserted: String,
}

impl Change {
    pub fn insert(start: usize, text: impl Into<String>) -> Self {
        Self {
            start,
            removed: String::new(),
            inserted: text.into(),
        }
    }

    /// Alteração que desfaz esta.
    pub fn inverse(&self) -> Self {
        Self {
            start: self.start,
            removed: self.inserted.clone(),
            inserted: self.removed.clone(),
        }
    }

    /// Fim do trecho inserido, depois de aplicada.
    pub fn inserted_end(&self) -> usize {
        self.start + self.inserted.len()
    }

    /// Fim do trecho removido, antes de aplicada.
    pub fn removed_end(&self) -> usize {
        self.start + self.removed.len()
    }

    /// Posição equivalente depois da alteração. Uma posição dentro do trecho
    /// removido vai para o fim do texto inserido.
    pub fn map(&self, byte: usize) -> usize {
        if byte <= self.start {
            byte
        } else if byte >= self.removed_end() {
            byte - self.removed.len() + self.inserted.len()
        } else {
            self.inserted_end()
        }
    }
}

/// Alterações aplicadas juntas e desfeitas juntas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transaction {
    changes: Vec<Change>,
}

impl Transaction {
    pub fn new() -> Self {
        Self::default()
    }

    /// Transação de uma alteração só. Alterações vazias são descartadas.
    pub fn single(change: Change) -> Self {
        let mut transaction = Self::new();
        transaction.push(change);
        transaction
    }

    /// Acrescenta uma alteração, que vale para o texto depois das anteriores.
    pub fn push(&mut self, change: Change) {
        if change.removed != change.inserted {
            self.changes.push(change);
        }
    }

    /// Acrescenta as alterações de outra transação.
    pub fn extend(&mut self, other: Transaction) {
        self.changes.extend(other.changes);
    }

    pub fn changes(&self) -> &[Change] {
        &self.changes
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// Transação que desfaz esta: alterações invertidas, em ordem contrária.
    pub fn inverse(&self) -> Self {
        Self {
            changes: self.changes.iter().rev().map(Change::inverse).collect(),
        }
    }

    /// Posição equivalente depois de todas as alterações.
    pub fn map(&self, byte: usize) -> usize {
        self.changes
            .iter()
            .fold(byte, |byte, change| change.map(byte))
    }

    /// Aplica as alterações ao buffer.
    ///
    /// # Panics
    ///
    /// Se uma alteração cair fora de uma fronteira de caractere. Em modo de
    /// depuração, também se o texto removido não for o que está no buffer.
    pub fn apply<S: TextStorage>(&self, buffer: &mut Buffer<S>) {
        for change in &self.changes {
            buffer.apply(change);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::line_ending::LineEnding;

    #[test]
    fn inverse_restores_the_text() {
        let mut buffer: Buffer = Buffer::from_text("abc def", LineEnding::Lf);
        let mut transaction = Transaction::new();
        transaction.push(Change {
            start: 0,
            removed: "abc".into(),
            inserted: "x".into(),
        });
        transaction.push(Change::insert(2, "yz"));
        transaction.apply(&mut buffer);
        assert_eq!(buffer.text(), "x yzdef");
        transaction.inverse().apply(&mut buffer);
        assert_eq!(buffer.text(), "abc def");
    }

    #[test]
    fn maps_positions_through_changes() {
        let change = Change {
            start: 2,
            removed: "cd".into(),
            inserted: "XYZ".into(),
        };
        assert_eq!(change.map(1), 1);
        assert_eq!(change.map(2), 2);
        assert_eq!(change.map(3), 5);
        assert_eq!(change.map(6), 7);
        assert!(Transaction::single(Change::insert(0, "")).is_empty());
    }
}
