//! Renomear pelo servidor de linguagem (N.4).
//!
//! F2 abre um diálogo com a palavra sob o cursor. O servidor devolve as
//! trocas de todos os arquivos (`WorkspaceEdit`); o editor as aplica nos
//! documentos, abrindo os que estavam fechados, sem gravar: cada documento
//! ganha um passo de desfazer e fica como modificado até ser salvo.

use super::{Viewer, dialog::DialogState, dialog::Modal};
use crate::lsp::{Answer, Query};
use rte_core::app::DocumentId;
use std::ops::Range;

impl Viewer {
    /// F2: diálogo com o nome sob o cursor.
    pub(super) fn open_rename(&mut self) {
        self.hover = None;
        self.close_completion();
        let Some(id) = self.app.state.active() else {
            return;
        };
        let Some(content) = self.texts.get(id) else {
            return;
        };
        let editor = &content.editor;
        let buffer = editor.buffer();
        let word = self.word_around(id, editor.selection().head);
        let input = buffer.slice(word);
        let revision = buffer.revision();
        self.dialog = Some(DialogState {
            kind: Modal::Rename {
                document: id,
                revision,
                input,
                error: None,
            },
            selected: 0,
        });
    }

    /// "Renomear" no diálogo: pede ao servidor.
    pub(super) fn confirm_rename(&mut self) {
        let Some(DialogState {
            kind:
                Modal::Rename {
                    document,
                    revision,
                    input,
                    ..
                },
            ..
        }) = &self.dialog
        else {
            return;
        };
        let (document, revision, name) = (*document, *revision, input.trim().to_owned());
        let error = if name.is_empty() {
            Some("Digite o novo nome.")
        } else if self.app.state.active() != Some(document)
            || self
                .texts
                .get(document)
                .is_none_or(|content| content.editor.buffer().revision() != revision)
        {
            Some("O documento mudou; feche e renomeie de novo.")
        } else {
            None
        };
        if let Some(error) = error {
            if let Some(DialogState {
                kind: Modal::Rename { error: slot, .. },
                ..
            }) = self.dialog.as_mut()
            {
                *slot = Some(error.into());
            }
            return;
        }
        self.dialog = None;
        // O servidor calcula as trocas sobre o texto de agora: um documento
        // que mudar até a resposta recusa o renomear.
        let revisions = self
            .app
            .state
            .documents()
            .iter()
            .filter_map(|doc| {
                let revision = self.texts.get(doc.id())?.editor.buffer().revision();
                Some((doc.id(), revision))
            })
            .collect();
        self.rename_wanted = self
            .send_query_text(Query::Rename, false, &name)
            .map(|ticket| (ticket, revisions));
    }

    /// Resposta do servidor ao renomear.
    pub(super) fn rename_answer(&mut self, answer: Answer) {
        let Answer::Rename {
            ticket,
            document,
            revision,
            changes,
        } = answer
        else {
            return;
        };
        let revisions = match self.rename_wanted.take() {
            Some((wanted, revisions)) if wanted == ticket => revisions,
            other => {
                self.rename_wanted = other;
                return;
            }
        };
        let files = match changes {
            Ok(files) => files,
            Err(message) => {
                self.message = Some(message);
                return;
            }
        };
        if files.iter().all(|file| file.edits.is_empty()) {
            self.message = Some("Nada para renomear aqui.".into());
            return;
        }
        // Nenhum documento aberto (o de origem incluso) pode ter mudado.
        let changed_since = |id: DocumentId, before: u64| {
            self.texts
                .get(id)
                .is_none_or(|content| content.editor.buffer().revision() != before)
        };
        if changed_since(document, revision)
            || files.iter().any(|file| {
                self.app.state.find_path(&file.path).is_some_and(|id| {
                    revisions
                        .get(&id)
                        .is_none_or(|&before| changed_since(id, before))
                })
            })
        {
            self.message = Some("Um documento mudou antes da resposta; renomeie de novo.".into());
            return;
        }
        // Tudo ou nada: um arquivo fora do projeto recusa o renomear inteiro.
        let inside = |path: &std::path::Path| {
            self.root
                .as_deref()
                .is_some_and(|root| path.starts_with(root))
        };
        if files.iter().any(|file| !inside(&file.path)) {
            self.message =
                Some("O renomear mexeria em arquivos fora do projeto; nada foi trocado.".into());
            return;
        }
        let origin_head = self
            .texts
            .get(document)
            .map(|content| content.editor.selection().head);
        let mut changed_files: Vec<std::path::PathBuf> = Vec::new();
        let mut changed = 0;
        let mut failed = Vec::new();
        for file in files.iter().filter(|file| !file.edits.is_empty()) {
            let Some(id) = self.open_file(file.path.clone()) else {
                failed.push(file.path.clone());
                continue;
            };
            let Some(content) = self.texts.get(id) else {
                failed.push(file.path.clone());
                continue;
            };
            let buffer = content.editor.buffer();
            let edits: Vec<(Range<usize>, String)> = file
                .edits
                .iter()
                .map(|(range, text)| {
                    let start = range.start.to_byte(buffer, file.encoding);
                    (
                        start..range.end.to_byte(buffer, file.encoding).max(start),
                        text.clone(),
                    )
                })
                .collect();
            // No documento de origem, o cursor fica no nome trocado.
            let main = (id == document)
                .then(|| {
                    origin_head.and_then(|head| {
                        edits
                            .iter()
                            .position(|(range, _)| range.start <= head && head <= range.end)
                    })
                })
                .flatten()
                .unwrap_or(0);
            let mut applied = false;
            let result = self.texts.edit(&mut self.app.state, id, |editor| {
                applied = editor.replace_ranges(&edits, main);
            });
            if result.is_err() || !applied {
                failed.push(file.path.clone());
                continue;
            }
            if !changed_files.contains(&file.path) {
                changed_files.push(file.path.clone());
            }
            changed += edits.len();
        }
        if self.app.state.activate(document).is_ok() {
            self.follow_cursor(document);
        }
        let changed_files = changed_files.len();
        self.message = Some(if failed.is_empty() {
            format!(
                "Renomeado: {changed} {} em {changed_files} {}. Salve para gravar.",
                if changed == 1 { "troca" } else { "trocas" },
                if changed_files == 1 {
                    "arquivo"
                } else {
                    "arquivos"
                },
            )
        } else {
            format!(
                "Renomeado em {changed_files} {}, mas {} não {} trocas (somente leitura ou fora do lugar).",
                if changed_files == 1 {
                    "arquivo"
                } else {
                    "arquivos"
                },
                failed.len(),
                if failed.len() == 1 {
                    "recebeu as"
                } else {
                    "receberam as"
                },
            )
        });
    }

    /// Palavra que contém o byte (ou termina nele).
    fn word_around(&self, document: DocumentId, byte: usize) -> Range<usize> {
        let Some(content) = self.texts.get(document) else {
            return byte..byte;
        };
        let buffer = content.editor.buffer();
        let line = buffer.line_range(buffer.byte_to_line(byte));
        let word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let before: usize = buffer
            .slice(line.start..byte)
            .chars()
            .rev()
            .take_while(|&ch| word(ch))
            .map(char::len_utf8)
            .sum();
        let after: usize = buffer
            .slice(byte..line.end)
            .chars()
            .take_while(|&ch| word(ch))
            .map(char::len_utf8)
            .sum();
        byte - before..byte + after
    }
}
