//! Desfazer e refazer (J.07).
//!
//! Cada entrada guarda a transação e as seleções antes e depois dela. Digitação
//! contínua vira uma entrada só, assim como apagar caractere por caractere: o
//! grupo fecha quando o cursor se move, quando a edição muda de tipo, em uma
//! nova linha ou quando [`History::break_group`] é chamado.

use crate::{edit::Transaction, selection::Selection};

/// Tipo de edição, usado para agrupar entradas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditKind {
    /// Texto digitado.
    Typing,
    /// Apagar para trás, como o Backspace.
    DeleteBackward,
    /// Apagar para a frente, como o Delete.
    DeleteForward,
    /// Qualquer outra edição; nunca é agrupada.
    Other,
}

/// Entrada do histórico.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub transaction: Transaction,
    pub before: Selection,
    pub after: Selection,
    pub kind: EditKind,
}

/// Pilhas de desfazer e refazer.
#[derive(Debug, Clone)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    group_open: bool,
    limit: usize,
    /// Quantas entradas de desfazer correspondem ao texto salvo; `None` quando
    /// o estado salvo não pode mais ser alcançado.
    saved: Option<usize>,
}

impl Default for History {
    fn default() -> Self {
        Self::new(History::DEFAULT_LIMIT)
    }
}

impl History {
    /// Número de entradas guardadas por padrão.
    pub const DEFAULT_LIMIT: usize = 1_000;

    pub fn new(limit: usize) -> Self {
        Self {
            undo: Vec::new(),
            redo: Vec::new(),
            group_open: false,
            limit: limit.max(1),
            saved: Some(0),
        }
    }

    /// Registra uma edição já aplicada ao buffer.
    pub fn record(&mut self, entry: Entry) {
        if entry.transaction.is_empty() {
            return;
        }
        self.redo.clear();
        if self.saved.is_some_and(|saved| saved > self.undo.len()) {
            self.saved = None;
        }
        let groups = self.group_open
            && self
                .undo
                .last()
                .is_some_and(|last| self.saved != Some(self.undo.len()) && continues(last, &entry));
        if groups {
            let last = self.undo.last_mut().expect("entrada anterior");
            last.transaction.extend(entry.transaction);
            last.after = entry.after;
        } else {
            self.undo.push(entry);
            if self.undo.len() > self.limit {
                self.undo.remove(0);
                self.saved = self.saved.and_then(|saved| saved.checked_sub(1));
            }
        }
        let last = self.undo.last().expect("entrada registrada");
        self.group_open = last.kind != EditKind::Other && !ends_line(last);
    }

    /// Fecha o grupo atual: a próxima edição vira uma entrada nova.
    pub fn break_group(&mut self) {
        self.group_open = false;
    }

    /// Retira a última entrada para desfazer. Quem chama aplica o inverso.
    pub fn undo(&mut self) -> Option<&Entry> {
        self.group_open = false;
        let entry = self.undo.pop()?;
        self.redo.push(entry);
        self.redo.last()
    }

    /// Retira a última entrada desfeita para refazer. Quem chama a reaplica.
    pub fn redo(&mut self) -> Option<&Entry> {
        self.group_open = false;
        let entry = self.redo.pop()?;
        self.undo.push(entry);
        self.undo.last()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Marca o estado atual como salvo.
    pub fn mark_saved(&mut self) {
        self.saved = Some(self.undo.len());
        self.group_open = false;
    }

    /// Esquece o ponto salvo: nenhum estado do histórico corresponde mais ao
    /// arquivo, por exemplo depois de o arquivo mudar fora do editor.
    pub fn forget_saved(&mut self) {
        self.saved = None;
    }

    /// Indica se o texto está como no último salvamento.
    pub fn is_saved(&self) -> bool {
        self.saved == Some(self.undo.len())
    }
}

/// A nova entrada continua a anterior: mesmo tipo agrupável e trecho contíguo.
fn continues(last: &Entry, next: &Entry) -> bool {
    if last.kind != next.kind || last.after != next.before {
        return false;
    }
    let (Some(previous), [change]) = (
        last.transaction.changes().last(),
        next.transaction.changes(),
    ) else {
        return false;
    };
    match next.kind {
        EditKind::Typing => change.removed.is_empty() && change.start == previous.inserted_end(),
        EditKind::DeleteBackward => {
            change.inserted.is_empty() && change.removed_end() == previous.start
        }
        EditKind::DeleteForward => change.inserted.is_empty() && change.start == previous.start,
        EditKind::Other => false,
    }
}

/// A entrada termina com uma quebra de linha digitada.
fn ends_line(entry: &Entry) -> bool {
    entry.kind == EditKind::Typing
        && entry
            .transaction
            .changes()
            .last()
            .is_some_and(|change| change.inserted.ends_with('\n'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::Change;

    fn typed(at: usize, text: &str) -> Entry {
        Entry {
            transaction: Transaction::single(Change::insert(at, text)),
            before: Selection::cursor(at),
            after: Selection::cursor(at + text.len()),
            kind: EditKind::Typing,
        }
    }

    #[test]
    fn groups_contiguous_typing_until_a_break() {
        let mut history = History::default();
        history.record(typed(0, "a"));
        history.record(typed(1, "b"));
        history.record(typed(2, "\n"));
        history.record(typed(3, "c"));
        assert_eq!(history.undo.len(), 2);
        history.break_group();
        history.record(typed(4, "d"));
        assert_eq!(history.undo.len(), 3);
        history.record(typed(9, "e"));
        assert_eq!(history.undo.len(), 4);
    }

    #[test]
    fn tracks_the_saved_state_across_undo_and_redo() {
        let mut history = History::default();
        assert!(history.is_saved());
        history.record(typed(0, "a"));
        history.mark_saved();
        history.record(typed(1, "b"));
        assert_eq!(history.undo.len(), 2, "salvar fecha o grupo");
        assert!(!history.is_saved());
        history.undo();
        assert!(history.is_saved());
        history.undo();
        history.record(typed(0, "z"));
        assert!(!history.is_saved());
        assert!(!history.can_redo());
    }

    #[test]
    fn drops_the_oldest_entries_over_the_limit() {
        let mut history = History::new(2);
        for at in 0..3 {
            history.break_group();
            history.record(typed(at, "x"));
        }
        assert_eq!(history.undo.len(), 2);
        assert!(!history.is_saved());
    }

    #[test]
    fn forgets_the_saved_state() {
        let mut history = History::default();
        history.forget_saved();
        assert!(!history.is_saved());
        history.mark_saved();
        assert!(history.is_saved());
    }
}
