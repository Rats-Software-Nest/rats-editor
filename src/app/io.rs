//! Fluxos de carregamento, salvamento e mudanças externas sobre um
//! [`DocumentStore`] (E.10, E.11 e E.12).

use super::{
    document::{ExternalChange, LoadFailure, LoadState},
    ids::DocumentId,
    state::{DestructiveAction, EditorState, Request},
    store::{DocumentStore, Expectation, FileStamp, StoreError},
};
use crate::error::StateError;
use std::path::PathBuf;

/// Resultado de um carregamento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoadOutcome {
    /// O documento ficou `Ready`; os bytes seguem para o motor de texto.
    Loaded(Vec<u8>),
    /// O documento ficou `Failed`; pode ser recuperado com nova tentativa.
    Failed(LoadFailure),
}

/// Motivo de uma gravação recusada pelo armazenamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveFailure {
    PermissionDenied,
    NotFound,
    Other,
}

/// Resultado de um salvamento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// Conteúdo gravado; a revisão informada passou a ser a salva.
    Saved(FileStamp),
    /// O arquivo mudou fora do editor; nada foi gravado e a mudança ficou
    /// registrada no documento para o usuário decidir.
    Conflict(ExternalChange),
    /// O armazenamento recusou a gravação; o estado não mudou.
    Failed(SaveFailure),
}

/// Como resolver uma mudança externa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalResolution {
    /// Mantém o conteúdo do editor; o próximo salvamento substitui o arquivo.
    KeepMine,
    /// Lê o arquivo de novo, descartando alterações locais após confirmação.
    Reload,
}

impl EditorState {
    /// Lê um documento em `Loading` e conclui o carregamento.
    pub fn load(
        &mut self,
        store: &mut dyn DocumentStore,
        id: DocumentId,
    ) -> Result<LoadOutcome, StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if document.load_state() != LoadState::Loading {
            return Err(StateError::InvalidLoadTransition(id));
        }
        let Some(path) = document.path().map(PathBuf::from) else {
            return Err(StateError::Untitled(id));
        };
        Ok(match store.read(&path) {
            Ok(loaded) => {
                document.set_file(Some(loaded.stamp), loaded.read_only);
                document.set_external(None);
                document.set_load(LoadState::Ready);
                LoadOutcome::Loaded(loaded.content)
            }
            Err(error) => {
                let failure = LoadFailure::from_store(error);
                document.set_load(LoadState::Failed(failure));
                LoadOutcome::Failed(failure)
            }
        })
    }

    /// Salva o conteúdo da revisão informada no caminho do documento.
    ///
    /// A gravação só acontece se o arquivo continuar como na última leitura ou
    /// gravação. Caso contrário, devolve [`SaveOutcome::Conflict`] sem gravar.
    pub fn save(
        &mut self,
        store: &mut dyn DocumentStore,
        id: DocumentId,
        content: &[u8],
        revision: u64,
    ) -> Result<SaveOutcome, StateError> {
        let (path, stamp) = self.saveable(id, revision)?;
        let Some(path) = path else {
            return Err(StateError::Untitled(id));
        };
        let document = self.document_mut(id)?;
        if document.is_read_only() {
            return Err(StateError::ReadOnly(id));
        }
        let expectation = match (document.is_tracked(), stamp) {
            (true, Some(stamp)) => Expectation::Unchanged(stamp),
            (true, None) => Expectation::Absent,
            // Carregado fora do contrato: não há marca para comparar.
            (false, _) => Expectation::Any,
        };
        self.write(store, id, path, content, revision, expectation)
    }

    /// Salva o documento num caminho novo, que passa a ser o dele.
    ///
    /// Recusa um caminho já aberto em outro documento. A substituição de um
    /// arquivo existente no destino deve ter sido confirmada pelo diálogo de
    /// salvamento antes desta chamada.
    pub fn save_as(
        &mut self,
        store: &mut dyn DocumentStore,
        id: DocumentId,
        path: impl Into<PathBuf>,
        content: &[u8],
        revision: u64,
    ) -> Result<SaveOutcome, StateError> {
        let path = path.into();
        self.saveable(id, revision)?;
        match self.find_path(&path) {
            // Salvar como no próprio caminho é um salvamento comum, com detecção
            // de conflito.
            Some(other) if other == id => return self.save(store, id, content, revision),
            Some(other) => return Err(StateError::AlreadyOpen(other)),
            None => {}
        }
        let outcome = self.write(store, id, path.clone(), content, revision, Expectation::Any)?;
        if matches!(outcome, SaveOutcome::Saved(_)) {
            let document = self.document_mut(id)?;
            document.set_path(path);
            document.set_file(document.stamp(), false);
        }
        Ok(outcome)
    }

    /// Compara cada documento com o armazenamento e registra mudanças externas.
    ///
    /// Devolve os documentos cuja situação mudou nesta verificação. Documentos
    /// sem caminho, ainda não carregados ou que nunca passaram pelo armazenamento
    /// são ignorados; falhas de consulta não alteram o documento.
    pub fn check_external(
        &mut self,
        store: &mut dyn DocumentStore,
    ) -> Result<Vec<(DocumentId, Option<ExternalChange>)>, StateError> {
        self.ensure_open()?;
        let mut changed = Vec::new();
        for document in self.documents_mut() {
            let ready = document.is_ready() && document.is_tracked();
            let (Some(path), true) = (document.path().map(PathBuf::from), ready) else {
                continue;
            };
            let Ok(current) = store.stamp(&path) else {
                continue;
            };
            let change = match (current, document.stamp()) {
                (current, known) if current == known => None,
                (None, Some(_)) => Some(ExternalChange::Deleted),
                (Some(stamp), _) => Some(ExternalChange::Modified(stamp)),
                (None, None) => None,
            };
            if change != document.external_change() {
                document.set_external(change);
                changed.push((document.id(), change));
            }
        }
        Ok(changed)
    }

    /// Resolve a mudança externa registrada num documento.
    ///
    /// `KeepMine` aceita o arquivo atual como base do próximo salvamento e marca
    /// o documento como modificado, pois o conteúdo do editor difere do arquivo.
    /// `Reload` volta o documento a `Loading`; se houver alterações não salvas,
    /// passa antes pela confirmação destrutiva. Um arquivo apagado não pode ser
    /// recarregado (`StateError::FileDeleted`), para não descartar o único
    /// conteúdo que resta.
    pub fn resolve_external(
        &mut self,
        id: DocumentId,
        resolution: ExternalResolution,
    ) -> Result<Request, StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        let Some(change) = document.external_change() else {
            return Err(StateError::NoExternalChange(id));
        };
        match resolution {
            ExternalResolution::KeepMine => {
                document.set_stamp(match change {
                    ExternalChange::Modified(stamp) => Some(stamp),
                    ExternalChange::Deleted => None,
                });
                document.set_external(None);
                if !document.is_modified() {
                    document.record_edit();
                }
                Ok(Request::Completed)
            }
            ExternalResolution::Reload if change == ExternalChange::Deleted => {
                Err(StateError::FileDeleted(id))
            }
            ExternalResolution::Reload => self.request(DestructiveAction::Reload(id)),
        }
    }

    /// Valida um salvamento e devolve o caminho e a marca atuais.
    fn saveable(
        &mut self,
        id: DocumentId,
        revision: u64,
    ) -> Result<(Option<PathBuf>, Option<FileStamp>), StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if !document.is_ready() {
            return Err(StateError::DocumentNotReady(id));
        }
        if revision > document.revision() {
            return Err(StateError::FutureRevision(id));
        }
        Ok((document.path().map(PathBuf::from), document.stamp()))
    }

    fn write(
        &mut self,
        store: &mut dyn DocumentStore,
        id: DocumentId,
        path: PathBuf,
        content: &[u8],
        revision: u64,
        expectation: Expectation,
    ) -> Result<SaveOutcome, StateError> {
        let result = store.write(&path, content, expectation);
        let document = self.document_mut(id)?;
        Ok(match result {
            Ok(stamp) => {
                document.set_stamp(Some(stamp));
                document.set_external(None);
                document.mark_saved(revision);
                SaveOutcome::Saved(stamp)
            }
            Err(StoreError::Conflict(current)) => {
                let change = current.map_or(ExternalChange::Deleted, ExternalChange::Modified);
                document.set_external(Some(change));
                SaveOutcome::Conflict(change)
            }
            Err(StoreError::PermissionDenied) => SaveOutcome::Failed(SaveFailure::PermissionDenied),
            Err(StoreError::NotFound) => SaveOutcome::Failed(SaveFailure::NotFound),
            Err(StoreError::InvalidData | StoreError::Other) => {
                SaveOutcome::Failed(SaveFailure::Other)
            }
        })
    }
}
