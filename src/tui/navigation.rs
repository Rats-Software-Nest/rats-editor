//! Hover e ir para a definição pelo servidor de linguagem (N.2).
//!
//! Alt+K pede a documentação do símbolo sob o cursor, que aparece numa
//! caixa perto dele até a próxima tecla. F12 vai para a definição, abrindo o
//! arquivo se preciso, e Alt+B volta ao ponto anterior (uma pilha de até 50
//! saltos).

use super::Viewer;
use crate::lsp::{self, Answer, Query, Target};
use rte_core::app::DocumentId;
use rte_text::Selection;
use std::path::PathBuf;

/// Quantos saltos a pilha de volta guarda.
const JUMPS: usize = 50;
/// Linhas mostradas na caixa do hover.
pub(crate) const HOVER_LINES: usize = 12;

/// Documentação aberta perto do cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HoverBox {
    pub document: DocumentId,
    pub text: String,
}

/// Ponto para onde Alt+B volta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Jump {
    document: DocumentId,
    path: Option<PathBuf>,
    selection: Selection,
}

impl Viewer {
    /// Alt+K e F12: pede ao servidor o que está sob o cursor.
    pub(super) fn ask_server(&mut self, query: Query) {
        self.hover = None;
        self.close_completion();
        self.send_query(query, false);
    }

    /// Envia o pedido na posição do cursor. Com `quiet`, uma recusa não vira
    /// aviso. Devolve o número do pedido, se ele saiu.
    pub(super) fn send_query(&mut self, query: Query, quiet: bool) -> Option<u64> {
        self.send_query_text(query, quiet, "")
    }

    /// Como [`Self::send_query`], com o texto de [`lsp::Lsp::query_text`].
    pub(super) fn send_query_text(&mut self, query: Query, quiet: bool, text: &str) -> Option<u64> {
        let state = &self.app.state;
        let document = state.active_document()?;
        let (Some(path), Some(content)) = (document.path(), self.texts.get(document.id())) else {
            if !quiet {
                self.message = Some("Salve o documento para usar o servidor de linguagem.".into());
            }
            return None;
        };
        let buffer = content.editor.buffer();
        let open = lsp::OpenDocument {
            id: document.id(),
            path,
            revision: buffer.revision(),
            stamp: document.stamp(),
            buffer,
        };
        let byte = content.editor.selection().head;
        match self.lsp.query_text(query, &open, byte, text) {
            Ok(ticket) => Some(ticket),
            Err(message) => {
                if !quiet {
                    self.message = Some(message);
                }
                None
            }
        }
    }

    /// Respostas que chegaram do servidor.
    pub(super) fn answered(&mut self, answers: Vec<Answer>) {
        for answer in answers {
            match answer {
                Answer::Hover {
                    document,
                    revision,
                    byte,
                    text,
                } => {
                    if !self.still_at(document, revision, byte) {
                        continue;
                    }
                    match text {
                        Some(text) => self.hover = Some(HoverBox { document, text }),
                        None => self.message = Some("Nenhuma informação aqui.".into()),
                    }
                }
                Answer::Definition {
                    document,
                    revision,
                    byte,
                    targets,
                } => {
                    if self.still_at(document, revision, byte) {
                        self.go_to_target(&targets);
                    }
                }
                answer @ Answer::Completion { .. } => self.completion_answer(answer),
                answer @ Answer::Rename { .. } => self.rename_answer(answer),
                answer @ Answer::Symbols { .. } => self.symbols_answer(answer),
                Answer::Failed {
                    ticket,
                    query: Query::DocumentSymbols | Query::WorkspaceSymbols,
                    ..
                } => self.symbols_failed(ticket),
                Answer::Failed {
                    ticket,
                    query: Query::Rename,
                    what,
                } => {
                    if self
                        .rename_wanted
                        .as_ref()
                        .is_some_and(|(wanted, _)| *wanted == ticket)
                    {
                        self.rename_wanted = None;
                        self.message = Some(format!("O servidor não informou {what}."));
                    }
                }
                Answer::Failed {
                    ticket,
                    query: Query::Completion,
                    ..
                } => self.completion_failed(ticket),
                Answer::Failed { what, .. } => {
                    self.message = Some(format!("O servidor não informou {what}."));
                }
            }
        }
    }

    /// A resposta só vale se o documento ainda está ativo, sem edição, e o
    /// cursor não saiu de onde o pedido foi feito.
    fn still_at(&self, document: DocumentId, revision: u64, byte: usize) -> bool {
        self.app.state.active() == Some(document)
            && self.texts.get(document).is_some_and(|content| {
                content.editor.buffer().revision() == revision
                    && content.editor.selection().head == byte
            })
    }

    pub(super) fn go_to_target(&mut self, targets: &[Target]) {
        let Some(target) = targets.first() else {
            self.message = Some("Definição não encontrada.".into());
            return;
        };
        let origin = self.current_jump();
        let Some(id) = self.open_file(target.path.clone()) else {
            return;
        };
        let Some(range) = self.texts.get(id).map(|content| {
            let buffer = content.editor.buffer();
            let start = target.start.to_byte(buffer, target.encoding);
            start..target.end.to_byte(buffer, target.encoding).max(start)
        }) else {
            return;
        };
        if let Some(origin) = origin {
            self.jumps.push(origin);
            if self.jumps.len() > JUMPS {
                self.jumps.remove(0);
            }
        }
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            editor.set_selection(Selection::new(range.start, range.end));
        });
        self.follow_cursor(id);
        if targets.len() > 1 {
            self.message = Some(format!(
                "{} definições; mostrando a primeira.",
                targets.len()
            ));
        }
    }

    fn current_jump(&self) -> Option<Jump> {
        let document = self.app.state.active_document()?;
        let selection = self.texts.get(document.id())?.editor.selection();
        Some(Jump {
            document: document.id(),
            path: document.path().map(PathBuf::from),
            selection,
        })
    }

    /// Alt+B: volta ao ponto de antes do último salto.
    pub(super) fn jump_back(&mut self) {
        self.hover = None;
        let Some(jump) = self.jumps.pop() else {
            self.message = Some("Nenhum ponto anterior.".into());
            return;
        };
        let id = if self.app.state.document(jump.document).is_some() {
            let _ = self.app.state.activate(jump.document);
            Some(jump.document)
        } else {
            // O documento foi fechado: reabre pelo caminho.
            jump.path.and_then(|path| self.open_file(path))
        };
        let Some(id) = id else {
            return;
        };
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            let end = editor.buffer().len_bytes();
            let anchor = jump.selection.anchor.min(end);
            let head = jump.selection.head.min(end);
            editor.set_selection(Selection::new(anchor, head));
        });
        self.follow_cursor(id);
    }
}
