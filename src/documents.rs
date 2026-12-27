//! Conteúdo dos documentos (J.10): o motor `rte-text` ligado ao estado.
//!
//! O estado de `rte-core` sabe quais documentos existem, se estão carregados, a
//! revisão e a revisão salva, mas não guarda texto. [`Texts`] guarda um
//! [`TextEditor`] por documento pronto e mantém as duas contagens em acordo:
//!
//! - cada operação que muda o texto registra uma edição no estado;
//! - desfazer ou refazer até o texto salvo volta a marcar o documento como salvo;
//! - salvar aplica os ajustes de salvamento, grava pelo estado (com detecção de
//!   conflito) e só então marca o texto como salvo;
//! - um documento somente leitura recusa operações que mudariam o texto.

use crate::platform::encoding::{decode, encode};
use rte_core::{
    app::{
        DocumentId, EditorState, ExternalResolution, Lifecycle, Request, SaveOutcome, StateError,
        store::DocumentStore,
    },
    config::{self, Settings},
};
use rte_text::{EditOptions, LineEnding, SaveOptions, TextEditor};
use std::collections::HashMap;

/// Texto de um documento e o que é preciso para gravá-lo de volta.
#[derive(Debug, Clone)]
pub struct Text {
    pub editor: TextEditor,
    /// O arquivo começava com a BOM do UTF-8; ela volta ao salvar.
    pub bom: bool,
    /// O arquivo tinha bytes que não são UTF-8 e foi aberto com substituições.
    pub lossy: bool,
}

/// Bytes prontos para gravar.
struct Prepared {
    bytes: Vec<u8>,
    revision: u64,
    /// Texto com os ajustes de salvamento, aplicado só depois de gravar.
    adjusted: Option<TextEditor>,
}

/// Editores de texto dos documentos abertos.
#[derive(Debug, Clone, Default)]
pub struct Texts {
    texts: HashMap<DocumentId, Text>,
    edit: EditOptions,
    save: SaveOptions,
    fallback: LineEnding,
}

impl Texts {
    /// Editores configurados por `settings.text`.
    pub fn new(settings: &Settings) -> Self {
        let mut texts = Self::default();
        texts.apply_settings(settings);
        texts
    }

    /// Aplica `settings.text` aos editores abertos e aos próximos.
    pub fn apply_settings(&mut self, settings: &Settings) {
        let text = &settings.text;
        self.edit = EditOptions {
            tab_width: usize::from(text.tab_width),
            indent_with_tabs: text.indentation == config::Indentation::Tabs,
            auto_indent: text.auto_indent,
        };
        self.save = SaveOptions {
            trim_trailing_whitespace: text.trim_trailing_whitespace,
            insert_final_newline: text.insert_final_newline,
        };
        self.fallback = match text.line_ending {
            config::LineEnding::Lf => LineEnding::Lf,
            config::LineEnding::CrLf => LineEnding::CrLf,
        };
        for text in self.texts.values_mut() {
            text.editor.set_options(self.edit);
        }
    }

    pub fn get(&self, id: DocumentId) -> Option<&Text> {
        self.texts.get(&id)
    }

    /// Recebe os bytes de um documento recém-carregado ou recarregado,
    /// substituindo o texto anterior. Arquivos sem fim de linha definido usam
    /// `text.line-ending`.
    pub fn loaded(&mut self, id: DocumentId, bytes: &[u8]) -> &Text {
        let decoded = decode(bytes);
        let text = Text {
            editor: TextEditor::from_text(&decoded.text, self.fallback, self.edit),
            bom: decoded.bom,
            lossy: decoded.lossy,
        };
        self.texts.insert(id, text);
        &self.texts[&id]
    }

    /// Cria um documento sem nome com texto vazio.
    pub fn open_untitled(&mut self, state: &mut EditorState) -> Result<DocumentId, StateError> {
        let id = state.open_untitled()?;
        self.texts.insert(
            id,
            Text {
                editor: TextEditor::from_text("", self.fallback, self.edit),
                bom: false,
                lossy: false,
            },
        );
        Ok(id)
    }

    /// Aplica uma operação ao editor do documento e registra no estado a
    /// edição, se o texto mudou. Movimentos de cursor não registram nada.
    ///
    /// Recusa documentos somente leitura ou sem texto carregado
    /// ([`StateError::DocumentNotReady`]).
    pub fn edit<R>(
        &mut self,
        state: &mut EditorState,
        id: DocumentId,
        operation: impl FnOnce(&mut TextEditor) -> R,
    ) -> Result<R, StateError> {
        let read_only = editable(state, id)?;
        let text = self
            .texts
            .get_mut(&id)
            .ok_or(StateError::DocumentNotReady(id))?;
        let before = text.editor.buffer().revision();
        // Num documento somente leitura, movimentos e buscas funcionam; uma
        // operação que mudaria o texto é desfeita restaurando a cópia (o rope
        // compartilha os dados, então copiar é barato).
        let backup = read_only.then(|| text.editor.clone());
        let result = operation(&mut text.editor);
        if text.editor.buffer().revision() != before {
            if let Some(backup) = backup {
                text.editor = backup;
                return Err(StateError::ReadOnly(id));
            }
            sync(state, id, &text.editor)?;
        }
        Ok(result)
    }

    /// Salva o documento no caminho dele.
    ///
    /// Os ajustes de salvamento (espaços no fim das linhas, quebra final) entram
    /// no histórico como uma edição e ficam mesmo se a gravação falhar. O texto
    /// só é marcado como salvo depois de gravado.
    pub fn save(
        &mut self,
        state: &mut EditorState,
        store: &mut dyn DocumentStore,
        id: DocumentId,
    ) -> Result<SaveOutcome, StateError> {
        let document = state.document(id).ok_or(StateError::UnknownDocument(id))?;
        if document.path().is_none() {
            return Err(StateError::Untitled(id));
        }
        if document.is_read_only() {
            return Err(StateError::ReadOnly(id));
        }
        let prepared = self.prepare(state, id)?;
        let outcome = state.save(store, id, &prepared.bytes, prepared.revision)?;
        self.finish(state, id, outcome, prepared.adjusted)?;
        Ok(outcome)
    }

    /// Salva o documento num caminho novo, que passa a ser o dele.
    ///
    /// Vale também para um arquivo sem permissão de escrita, que pode ser salvo
    /// com outro nome. Só um texto aberto com substituições (bytes que não eram
    /// UTF-8) é recusado, porque gravá-lo perderia os bytes originais.
    pub fn save_as(
        &mut self,
        state: &mut EditorState,
        store: &mut dyn DocumentStore,
        id: DocumentId,
        path: impl Into<std::path::PathBuf>,
    ) -> Result<SaveOutcome, StateError> {
        let path = path.into();
        // As recusas do estado vêm antes dos ajustes de salvamento.
        match state.find_path(&path) {
            Some(other) if other == id => return self.save(state, store, id),
            Some(other) => return Err(StateError::AlreadyOpen(other)),
            None => {}
        }
        let prepared = self.prepare(state, id)?;
        let outcome = state.save_as(store, id, path, &prepared.bytes, prepared.revision)?;
        self.finish(state, id, outcome, prepared.adjusted)?;
        Ok(outcome)
    }

    /// Aplica os ajustes de salvamento e devolve os bytes e a revisão. Só é
    /// chamado depois das verificações que podem recusar o salvamento, para que
    /// uma recusa não mude o texto.
    fn prepare(&mut self, state: &mut EditorState, id: DocumentId) -> Result<Prepared, StateError> {
        let read_only = editable(state, id)?;
        let save = self.save;
        let text = self
            .texts
            .get_mut(&id)
            .ok_or(StateError::DocumentNotReady(id))?;
        if text.lossy {
            return Err(StateError::ReadOnly(id));
        }
        let bom = text.bom;
        if read_only {
            // Somente leitura (salvar como): os ajustes vão para uma cópia, que
            // só substitui o texto depois de gravada.
            let mut copy = text.editor.clone();
            let content = copy.prepare_save(save);
            let revision = state
                .document(id)
                .ok_or(StateError::UnknownDocument(id))?
                .revision();
            return Ok(Prepared {
                bytes: encode(&content, bom),
                revision,
                adjusted: Some(copy),
            });
        }
        let before = text.editor.buffer().revision();
        let content = text.editor.prepare_save(save);
        if text.editor.buffer().revision() != before {
            sync(state, id, &text.editor)?;
        }
        let revision = state
            .document(id)
            .ok_or(StateError::UnknownDocument(id))?
            .revision();
        Ok(Prepared {
            bytes: encode(&content, bom),
            revision,
            adjusted: None,
        })
    }

    fn finish(
        &mut self,
        state: &mut EditorState,
        id: DocumentId,
        outcome: SaveOutcome,
        adjusted: Option<TextEditor>,
    ) -> Result<(), StateError> {
        let (SaveOutcome::Saved(_), Some(text)) = (outcome, self.texts.get_mut(&id)) else {
            return Ok(());
        };
        if let Some(adjusted) = adjusted {
            let changed = adjusted.buffer().revision() != text.editor.buffer().revision();
            text.editor = adjusted;
            if changed {
                let revision = state.record_edit(id)?;
                state.mark_saved(id, revision)?;
            }
        }
        text.editor.mark_saved();
        Ok(())
    }

    /// Resolve uma mudança externa. `KeepMine` também faz o texto deixar de
    /// corresponder ao arquivo, para que desfazer até a versão carregada não o
    /// marque como salvo. Depois de `Reload` confirmado, os bytes novos chegam
    /// por [`Texts::loaded`].
    pub fn resolve_external(
        &mut self,
        state: &mut EditorState,
        id: DocumentId,
        resolution: ExternalResolution,
    ) -> Result<Request, StateError> {
        let request = state.resolve_external(id, resolution)?;
        if resolution == ExternalResolution::KeepMine
            && let Some(text) = self.texts.get_mut(&id)
        {
            text.editor.forget_saved();
        }
        self.retain_ready(state);
        Ok(request)
    }

    /// Descarta os textos de documentos que deixaram de estar prontos
    /// (fechados, ou voltando a carregar para um recarregamento).
    pub fn retain_ready(&mut self, state: &EditorState) {
        self.texts.retain(|&id, _| {
            state
                .document(id)
                .is_some_and(|document| document.is_ready())
        });
    }
}

/// Confere, antes de tocar no texto, que o estado aceitará registrar uma
/// edição: aplicação aberta e documento pronto. Devolve se é somente leitura.
fn editable(state: &EditorState, id: DocumentId) -> Result<bool, StateError> {
    if state.lifecycle() == Lifecycle::Closed {
        return Err(StateError::Closed);
    }
    let document = state.document(id).ok_or(StateError::UnknownDocument(id))?;
    if !document.is_ready() {
        return Err(StateError::DocumentNotReady(id));
    }
    Ok(document.is_read_only())
}

/// Registra a edição e, se o texto voltou ao estado salvo, marca a nova
/// revisão como salva.
fn sync(state: &mut EditorState, id: DocumentId, editor: &TextEditor) -> Result<(), StateError> {
    let revision = state.record_edit(id)?;
    if !editor.is_modified() {
        state.mark_saved(id, revision)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::FsStore;
    use rte_core::{
        app::{Decision, LoadOutcome, SessionId},
        modes::Mode,
    };
    use std::fs;

    fn running() -> EditorState {
        let mut state = EditorState::new(SessionId::generate(), Mode::Minimal);
        state.start().unwrap();
        state
    }

    fn open(state: &mut EditorState, texts: &mut Texts, path: &std::path::Path) -> DocumentId {
        let id = state.open_path(path).unwrap();
        let LoadOutcome::Loaded(bytes) = state.load(&mut FsStore::new(), id).unwrap() else {
            panic!("falha ao carregar");
        };
        texts.loaded(id, &bytes);
        id
    }

    #[test]
    fn edits_undo_and_save_keep_revisions_in_step() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "\u{feff}linha  \r\n").unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = open(&mut state, &mut texts, &path);

        texts
            .edit(&mut state, id, |editor| editor.move_document_end(false))
            .unwrap();
        assert!(!state.document(id).unwrap().is_modified());

        texts
            .edit(&mut state, id, |editor| editor.insert("x"))
            .unwrap();
        assert!(state.document(id).unwrap().is_modified());
        texts.edit(&mut state, id, TextEditor::undo).unwrap();
        assert!(!state.document(id).unwrap().is_modified());
        texts.edit(&mut state, id, TextEditor::redo).unwrap();
        assert!(state.document(id).unwrap().is_modified());

        let mut settings = Settings::default();
        settings.text.trim_trailing_whitespace = true;
        texts.apply_settings(&settings);
        let outcome = texts.save(&mut state, &mut FsStore::new(), id).unwrap();
        assert!(matches!(outcome, SaveOutcome::Saved(_)));
        assert!(!state.document(id).unwrap().is_modified());
        assert!(!texts.get(id).unwrap().editor.is_modified());
        // BOM e CRLF preservados, espaços do fim removidos, quebra final.
        assert_eq!(
            fs::read(&path).unwrap(),
            "\u{feff}linha\r\nx\r\n".as_bytes()
        );

        texts.edit(&mut state, id, TextEditor::undo).unwrap();
        assert!(state.document(id).unwrap().is_modified());
    }

    #[test]
    fn conflicts_keep_the_text_unsaved() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "um").unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = open(&mut state, &mut texts, &path);
        texts
            .edit(&mut state, id, |editor| editor.insert("!"))
            .unwrap();

        fs::write(&path, "outro programa").unwrap();
        let outcome = texts.save(&mut state, &mut FsStore::new(), id).unwrap();
        assert!(matches!(outcome, SaveOutcome::Conflict(_)));
        assert!(state.document(id).unwrap().is_modified());
        assert!(texts.get(id).unwrap().editor.is_modified());
        assert_eq!(fs::read_to_string(&path).unwrap(), "outro programa");

        // Recarregar descarta as alterações depois da confirmação.
        let request = texts
            .resolve_external(&mut state, id, ExternalResolution::Reload)
            .unwrap();
        if let Request::NeedsConfirmation(confirmation) = request {
            state
                .confirm(confirmation.token, Decision::Discard)
                .unwrap();
        }
        texts.retain_ready(&state);
        assert!(texts.get(id).is_none());
        let LoadOutcome::Loaded(bytes) = state.load(&mut FsStore::new(), id).unwrap() else {
            panic!("falha ao recarregar");
        };
        assert_eq!(texts.loaded(id, &bytes).editor.text(), "outro programa");
    }

    #[test]
    fn keeping_my_version_stays_unsaved_after_undo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "um").unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = open(&mut state, &mut texts, &path);
        fs::write(&path, "outro programa").unwrap();
        state.check_external(&mut FsStore::new()).unwrap();
        texts
            .resolve_external(&mut state, id, ExternalResolution::KeepMine)
            .unwrap();
        texts
            .edit(&mut state, id, |editor| editor.insert("!"))
            .unwrap();
        texts.edit(&mut state, id, TextEditor::undo).unwrap();
        assert!(state.document(id).unwrap().is_modified());
    }

    #[test]
    fn read_only_documents_refuse_edits_but_allow_movement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("latin1.txt");
        fs::write(&path, b"caf\xE9").unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = open(&mut state, &mut texts, &path);
        assert!(texts.get(id).unwrap().lossy);
        texts
            .edit(&mut state, id, |editor| editor.move_document_end(false))
            .unwrap();
        assert_eq!(texts.get(id).unwrap().editor.cursor().column, 4);
        assert_eq!(
            texts
                .edit(&mut state, id, |editor| editor.insert("x"))
                .unwrap_err(),
            StateError::ReadOnly(id)
        );
        assert_eq!(
            texts.save(&mut state, &mut FsStore::new(), id).unwrap_err(),
            StateError::ReadOnly(id)
        );
        assert_eq!(
            texts
                .save_as(
                    &mut state,
                    &mut FsStore::new(),
                    id,
                    dir.path().join("b.txt")
                )
                .unwrap_err(),
            StateError::ReadOnly(id)
        );
        assert_eq!(texts.get(id).unwrap().editor.text(), "caf\u{FFFD}");
        assert_eq!(fs::read(&path).unwrap(), b"caf\xE9");
    }

    #[cfg(unix)]
    #[test]
    fn unwritable_files_can_be_saved_elsewhere() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ro.txt");
        fs::write(&path, "texto  ").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = open(&mut state, &mut texts, &path);
        let mut settings = Settings::default();
        settings.text.trim_trailing_whitespace = true;
        texts.apply_settings(&settings);
        // Uma recusa não aplica os ajustes ao texto somente leitura.
        let missing = dir.path().join("nao-existe/copia.txt");
        let outcome = texts
            .save_as(&mut state, &mut FsStore::new(), id, &missing)
            .unwrap();
        assert!(matches!(outcome, SaveOutcome::Failed(_)));
        assert_eq!(texts.get(id).unwrap().editor.text(), "texto  ");
        assert!(!state.document(id).unwrap().is_modified());
        let copy = dir.path().join("copia.txt");
        let outcome = texts
            .save_as(&mut state, &mut FsStore::new(), id, &copy)
            .unwrap();
        assert!(matches!(outcome, SaveOutcome::Saved(_)));
        assert_eq!(fs::read_to_string(&copy).unwrap(), "texto\n");
        assert_eq!(texts.get(id).unwrap().editor.text(), "texto\n");
        assert!(!state.document(id).unwrap().is_modified());
        assert!(!texts.get(id).unwrap().editor.is_modified());
        texts
            .edit(&mut state, id, |editor| editor.insert("x"))
            .unwrap();
    }

    #[test]
    fn refused_saves_and_edits_leave_the_text_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "um").unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let untitled = texts.open_untitled(&mut state).unwrap();
        texts
            .edit(&mut state, untitled, |editor| editor.insert("novo"))
            .unwrap();
        let revision = state.document(untitled).unwrap().revision();
        assert_eq!(
            texts
                .save(&mut state, &mut FsStore::new(), untitled)
                .unwrap_err(),
            StateError::Untitled(untitled)
        );
        assert_eq!(texts.get(untitled).unwrap().editor.text(), "novo");
        assert_eq!(state.document(untitled).unwrap().revision(), revision);

        // Salvar como sobre um documento aberto é recusado sem mudar o texto.
        let id = open(&mut state, &mut texts, &path);
        assert_eq!(
            texts
                .save_as(&mut state, &mut FsStore::new(), untitled, &path)
                .unwrap_err(),
            StateError::AlreadyOpen(id)
        );
        assert_eq!(texts.get(untitled).unwrap().editor.text(), "novo");
        assert_eq!(state.document(untitled).unwrap().revision(), revision);

        // Documento voltando a carregar: a edição é recusada antes de aplicar.
        fs::write(&path, "outro programa").unwrap();
        state.check_external(&mut FsStore::new()).unwrap();
        texts
            .resolve_external(&mut state, id, ExternalResolution::Reload)
            .unwrap();
        assert_eq!(
            texts
                .edit(&mut state, id, |editor| editor.insert("x"))
                .unwrap_err(),
            StateError::DocumentNotReady(id)
        );
    }

    #[test]
    fn untitled_documents_are_saved_with_save_as() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = running();
        let mut texts = Texts::new(&Settings::default());
        let id = texts.open_untitled(&mut state).unwrap();
        texts
            .edit(&mut state, id, |editor| editor.insert("novo"))
            .unwrap();
        assert_eq!(
            texts.save(&mut state, &mut FsStore::new(), id).unwrap_err(),
            StateError::Untitled(id)
        );
        let path = dir.path().join("novo.txt");
        let outcome = texts
            .save_as(&mut state, &mut FsStore::new(), id, &path)
            .unwrap();
        assert!(matches!(outcome, SaveOutcome::Saved(_)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "novo\n");
        assert!(!state.document(id).unwrap().is_modified());
    }
}
