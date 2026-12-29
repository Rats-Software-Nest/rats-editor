//! Completar código pelo servidor de linguagem (N.3).
//!
//! Ctrl+Espaço pede sugestões, e os caracteres de gatilho do servidor (como
//! `.` e `:`) também. A lista aparece sob o cursor e se filtra enquanto a
//! palavra é digitada; ↑/↓ escolhem, Enter ou Tab aceitam e Esc fecha.

use super::Viewer;
use crate::lsp::{Answer, Completion, Query};
use rats_input::{Chord, Key};
use rte_core::app::DocumentId;

/// Linhas visíveis da lista.
pub(crate) const COMPLETION_ROWS: usize = 10;

/// Lista de sugestões aberta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CompletionMenu {
    pub document: DocumentId,
    /// Início da palavra que está sendo completada.
    start: usize,
    /// Cursor quando o pedido foi feito.
    request: usize,
    items: Vec<Completion>,
    /// Índices de `items` que passam pelo filtro, já ordenados.
    pub shown: Vec<usize>,
    pub selected: usize,
    /// Primeira linha visível.
    pub scroll: usize,
    incomplete: bool,
}

impl CompletionMenu {
    pub fn item(&self, row: usize) -> &Completion {
        &self.items[self.shown[row]]
    }
}

/// Faz parte de um identificador.
fn word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl Viewer {
    /// Pede sugestões. `manual` (Ctrl+Espaço) explica quando não há servidor
    /// ou sugestão; o pedido de um gatilho fica em silêncio.
    pub(super) fn request_completion(&mut self, manual: bool) {
        self.hover = None;
        if self.send_query(Query::Completion, !manual) {
            self.completion_wanted = Some(manual);
        }
    }

    /// Tecla com a lista aberta. Devolve `true` se a tecla foi usada.
    pub(super) fn completion_key(&mut self, chord: Chord) -> bool {
        let Some(menu) = self.completion.as_mut() else {
            return false;
        };
        let plain = !chord.modifiers.control && !chord.modifiers.alt;
        let count = menu.shown.len();
        match chord.key {
            Key::Escape => self.completion = None,
            Key::Up if plain => menu.selected = (menu.selected + count - 1) % count,
            Key::Down if plain => menu.selected = (menu.selected + 1) % count,
            Key::PageUp if plain => menu.selected = menu.selected.saturating_sub(COMPLETION_ROWS),
            Key::PageDown if plain => {
                menu.selected = (menu.selected + COMPLETION_ROWS).min(count - 1);
            }
            Key::Enter | Key::Tab if plain && !chord.modifiers.shift => self.accept_completion(),
            _ => return false,
        }
        if let Some(menu) = self.completion.as_mut() {
            if menu.selected < menu.scroll {
                menu.scroll = menu.selected;
            } else if menu.selected >= menu.scroll + COMPLETION_ROWS {
                menu.scroll = menu.selected + 1 - COMPLETION_ROWS;
            }
        }
        true
    }

    /// Resposta do servidor com sugestões.
    pub(super) fn completion_answer(&mut self, answer: Answer) {
        let Answer::Completion {
            document,
            revision,
            byte,
            items,
            incomplete,
        } = answer
        else {
            return;
        };
        let manual = self.completion_wanted.take().unwrap_or(false);
        let Some(head) = self.typed_since(document, revision, byte) else {
            return;
        };
        if items.is_empty() {
            if manual {
                self.message = Some("Nenhuma sugestão aqui.".into());
            }
            self.completion = None;
            return;
        }
        let start = self.word_start(document, head);
        self.completion = Some(CompletionMenu {
            document,
            start,
            request: byte,
            items,
            shown: Vec::new(),
            selected: 0,
            scroll: 0,
            incomplete,
        });
        self.refilter_completion();
    }

    /// Depois de uma edição ou movimento: refiltra a lista, ou a fecha se o
    /// cursor saiu da palavra.
    pub(super) fn completion_after_edit(&mut self) {
        let Some(menu) = &self.completion else {
            return;
        };
        let still = self.app.state.active() == Some(menu.document)
            && self.texts.get(menu.document).is_some_and(|content| {
                let head = content.editor.selection().head;
                content.editor.selection().is_empty()
                    && head >= menu.start
                    && content
                        .editor
                        .buffer()
                        .slice(menu.start..head)
                        .chars()
                        .all(word_char)
            });
        if !still {
            self.completion = None;
            return;
        }
        if menu.incomplete {
            // A lista não veio inteira: o servidor filtra de novo.
            self.request_completion(false);
        }
        self.refilter_completion();
    }

    /// Texto digitado com a lista fechada: um caractere de gatilho pede
    /// sugestões.
    pub(super) fn completion_trigger(&mut self, typed: &str) {
        let Some(last) = typed.chars().last() else {
            return;
        };
        let Some(path) = self.app.state.active_document().and_then(|doc| doc.path()) else {
            return;
        };
        if self.lsp.completion_triggers(path).contains(&last) {
            self.request_completion(false);
        }
    }

    /// Aplica a sugestão escolhida.
    fn accept_completion(&mut self) {
        let Some(menu) = self.completion.take() else {
            return;
        };
        let item = menu.item(menu.selected).clone();
        let Some(content) = self.texts.get(menu.document) else {
            return;
        };
        let buffer = content.editor.buffer();
        let head = content.editor.selection().head;
        let typed = head - menu.request;
        // As posições do servidor valem para o texto do pedido: o que vem
        // depois do cursor de então andou com o que foi digitado.
        let to_byte = |position: crate::lsp::diagnostics::LspPosition| {
            let byte = position.to_byte(buffer, item.encoding);
            if byte > menu.request {
                byte + typed
            } else {
                byte
            }
        };
        let main = match item.range {
            Some(range) => to_byte(range.start).min(head)..to_byte(range.end).max(head),
            None => menu.start..head,
        };
        let mut edits = vec![(main.clone(), item.text.clone())];
        for (range, text) in &item.additional {
            edits.push((to_byte(range.start)..to_byte(range.end), text.clone()));
        }
        let id = menu.document;
        let result = self.texts.edit(&mut self.app.state, id, |editor| {
            // Trocas extras inválidas (sobrepostas, por exemplo) ficam de fora.
            if !editor.replace_ranges(&edits, 0) {
                editor.replace_ranges(&edits[..1], 0);
            }
        });
        if let Err(error) = result {
            self.message = Some(self.describe(&error));
        }
        self.follow_cursor(id);
    }

    /// Cursor atual se, desde o pedido, só foram digitadas letras de palavra
    /// logo depois dele no mesmo documento ativo.
    fn typed_since(&self, document: DocumentId, revision: u64, byte: usize) -> Option<usize> {
        if self.app.state.active() != Some(document) {
            return None;
        }
        let editor = &self.texts.get(document)?.editor;
        let head = editor.selection().head;
        if !editor.selection().is_empty() || head < byte {
            return None;
        }
        if head == byte {
            return (editor.buffer().revision() == revision).then_some(head);
        }
        editor
            .buffer()
            .slice(byte..head)
            .chars()
            .all(word_char)
            .then_some(head)
    }

    /// Começo da palavra que termina no byte.
    fn word_start(&self, document: DocumentId, head: usize) -> usize {
        let Some(content) = self.texts.get(document) else {
            return head;
        };
        let buffer = content.editor.buffer();
        let line = buffer.line_range(buffer.byte_to_line(head));
        let before = buffer.slice(line.start..head);
        let word: usize = before
            .chars()
            .rev()
            .take_while(|&ch| word_char(ch))
            .map(char::len_utf8)
            .sum();
        head - word
    }

    /// Filtra e ordena as sugestões pela palavra digitada.
    fn refilter_completion(&mut self) {
        let Some(menu) = &self.completion else {
            return;
        };
        let Some(content) = self.texts.get(menu.document) else {
            self.completion = None;
            return;
        };
        let head = content.editor.selection().head.max(menu.start);
        let prefix = content.editor.buffer().slice(menu.start..head);
        let Some(menu) = self.completion.as_mut() else {
            return;
        };
        let mut shown: Vec<(u8, usize)> = menu
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| rank(&item.filter, &prefix).map(|rank| (rank, index)))
            .collect();
        shown.sort_by(|a, b| {
            let (x, y) = (&menu.items[a.1], &menu.items[b.1]);
            a.0.cmp(&b.0)
                .then_with(|| x.sort.cmp(&y.sort))
                .then_with(|| x.label.cmp(&y.label))
        });
        menu.shown = shown.into_iter().map(|(_, index)| index).collect();
        if menu.shown.is_empty() {
            self.completion = None;
            return;
        }
        menu.selected = 0;
        menu.scroll = 0;
    }
}

/// Quão bem o texto casa com o que foi digitado: começo igual, começo sem
/// caixa, ou as letras em ordem. `None` quando não casa.
fn rank(candidate: &str, typed: &str) -> Option<u8> {
    if typed.is_empty() || candidate.starts_with(typed) {
        return Some(0);
    }
    let lower = candidate.to_lowercase();
    let typed = typed.to_lowercase();
    if lower.starts_with(&typed) {
        return Some(1);
    }
    let mut letters = lower.chars();
    typed
        .chars()
        .all(|wanted| letters.any(|ch| ch == wanted))
        .then_some(2)
}

#[cfg(test)]
mod tests {
    use super::rank;

    #[test]
    fn ranks_prefix_then_case_then_letters_in_order() {
        assert_eq!(rank("len", ""), Some(0));
        assert_eq!(rank("len", "le"), Some(0));
        assert_eq!(rank("Length", "le"), Some(1));
        assert_eq!(rank("is_empty", "ie"), Some(2));
        assert_eq!(rank("len", "x"), None);
        assert_eq!(rank("ab", "ba"), None);
    }
}
