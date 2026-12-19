//! Estado central da aplicação (B.02, B.03, B.06, B.08, B.09 e C.06).

use super::{
    document::{DocumentState, LoadFailure, LoadState},
    ids::{DocumentId, DocumentIds, SessionId},
};
use crate::{
    error::StateError,
    modes::{Mode, ModeState, ModeSwitch, Region},
};
use std::path::PathBuf;

/// Ciclo de vida da aplicação.
///
/// Transições válidas: `Starting → Running` quando o frontend fica pronto e
/// `Starting | Running → Closed` no encerramento. `Closed` é final.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lifecycle {
    Starting,
    Running,
    Closed,
}

/// Operação que descarta alterações não salvas se for confirmada.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestructiveAction {
    CloseDocument(DocumentId),
    Quit,
}

/// Identifica um pedido de confirmação. Cada pedido recebe um valor novo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ConfirmationToken(u64);

/// Pedido de confirmação entregue ao frontend para apresentar um diálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Confirmation {
    pub token: ConfirmationToken,
    pub action: DestructiveAction,
    /// Documentos cujas alterações seriam perdidas, na ordem das abas.
    pub affected: Vec<DocumentId>,
}

/// Resposta do usuário a uma [`Confirmation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Discard,
    Cancel,
}

/// Resultado de um pedido de fechamento ou encerramento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// A operação foi concluída.
    Completed,
    /// A operação aguarda confirmação porque descartaria alterações.
    NeedsConfirmation(Confirmation),
    /// O usuário cancelou; nada mudou.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    confirmation: Confirmation,
    /// Revisões observadas quando o pedido foi criado.
    revisions: Vec<(DocumentId, u64)>,
}

/// Estado central do editor, independente do frontend.
///
/// Concentra o ciclo de vida, a sessão, o modo corrente, os documentos abertos,
/// o documento ativo e a confirmação pendente. Toda mudança passa por métodos
/// que validam a transição e devolvem [`StateError`] quando ela não é permitida,
/// sem alterar o estado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorState {
    session: SessionId,
    lifecycle: Lifecycle,
    modes: ModeState,
    documents: Vec<DocumentState>,
    active: Option<DocumentId>,
    ids: DocumentIds,
    pending: Option<Pending>,
    last_token: u64,
}

impl EditorState {
    /// Cria o estado de uma sessão em `Starting`, sem documentos.
    pub fn new(session: SessionId, mode: Mode) -> Self {
        Self {
            session,
            lifecycle: Lifecycle::Starting,
            modes: ModeState::new(mode),
            documents: Vec::new(),
            active: None,
            ids: DocumentIds::default(),
            pending: None,
            last_token: 0,
        }
    }

    pub fn session(&self) -> SessionId {
        self.session
    }

    pub fn lifecycle(&self) -> Lifecycle {
        self.lifecycle
    }

    /// Modo de interface corrente.
    pub fn mode(&self) -> Mode {
        self.modes.current()
    }

    /// Modo corrente e ajustes de visibilidade de cada modo.
    pub fn modes(&self) -> &ModeState {
        &self.modes
    }

    /// Troca o modo sem reiniciar (C.06).
    ///
    /// Documentos, documento ativo, revisões, carregamentos e a confirmação
    /// pendente permanecem como estavam (C.07). Trocar para o modo corrente não
    /// muda nada. A troca não autoriza nem inicia ferramentas.
    pub fn switch_mode(&mut self, mode: Mode) -> Result<ModeSwitch, StateError> {
        self.ensure_open()?;
        let switch = ModeSwitch::new(self.modes.current(), mode);
        self.modes.set_current(mode);
        Ok(switch)
    }

    /// Mostra ou oculta uma região no modo corrente. O ajuste fica guardado
    /// para esse modo e volta quando o usuário retornar a ele.
    pub fn set_region_visible(&mut self, region: Region, visible: bool) -> Result<(), StateError> {
        self.set_region_visible_in(self.modes.current(), region, visible)
    }

    /// Mostra ou oculta uma região num modo qualquer, corrente ou não.
    pub fn set_region_visible_in(
        &mut self,
        mode: Mode,
        region: Region,
        visible: bool,
    ) -> Result<(), StateError> {
        self.ensure_open()?;
        if self.modes.set_visible(mode, region, visible) {
            Ok(())
        } else {
            Err(StateError::RegionLocked(region))
        }
    }

    /// Restaura a visibilidade padrão do modo corrente.
    pub fn reset_layout(&mut self) -> Result<(), StateError> {
        self.ensure_open()?;
        let mode = self.modes.current();
        self.modes.reset(mode);
        Ok(())
    }

    /// Documentos abertos, na ordem de abertura.
    pub fn documents(&self) -> &[DocumentState] {
        &self.documents
    }

    pub fn document(&self, id: DocumentId) -> Option<&DocumentState> {
        self.documents.iter().find(|document| document.id() == id)
    }

    pub fn active(&self) -> Option<DocumentId> {
        self.active
    }

    pub fn active_document(&self) -> Option<&DocumentState> {
        self.active.and_then(|id| self.document(id))
    }

    /// Documentos com alterações não salvas, na ordem das abas.
    pub fn unsaved(&self) -> Vec<DocumentId> {
        self.documents
            .iter()
            .filter(|document| document.is_modified())
            .map(DocumentState::id)
            .collect()
    }

    /// Confirmação aguardando resposta, se houver.
    pub fn pending_confirmation(&self) -> Option<&Confirmation> {
        self.pending.as_ref().map(|pending| &pending.confirmation)
    }

    /// Marca o frontend como pronto: `Starting → Running`.
    pub fn start(&mut self) -> Result<(), StateError> {
        match self.lifecycle {
            Lifecycle::Starting => {
                self.lifecycle = Lifecycle::Running;
                Ok(())
            }
            Lifecycle::Running => Err(StateError::AlreadyRunning),
            Lifecycle::Closed => Err(StateError::Closed),
        }
    }

    /// Encerra após uma falha de inicialização, sem pedir confirmação.
    ///
    /// Só é válido em `Starting`: nenhum documento pôde ser editado.
    pub fn abort_startup(&mut self) -> Result<(), StateError> {
        match self.lifecycle {
            Lifecycle::Starting => {
                self.close_all();
                Ok(())
            }
            Lifecycle::Running => Err(StateError::AlreadyRunning),
            Lifecycle::Closed => Err(StateError::Closed),
        }
    }

    /// Abre um documento sem nome, vazio e pronto, e o torna ativo.
    pub fn open_untitled(&mut self) -> Result<DocumentId, StateError> {
        self.ensure_open()?;
        let id = self.ids.next();
        self.push(DocumentState::untitled(id));
        Ok(id)
    }

    /// Registra a abertura de um caminho, em `Loading`, e o torna ativo.
    ///
    /// O estado não acessa o sistema de arquivos. Quem lê o arquivo informa o
    /// resultado com [`EditorState::finish_loading`].
    pub fn open_path(&mut self, path: impl Into<PathBuf>) -> Result<DocumentId, StateError> {
        self.ensure_open()?;
        let id = self.ids.next();
        self.push(DocumentState::from_path(id, path.into()));
        Ok(id)
    }

    /// Conclui o carregamento: `Loading → Ready` ou `Loading → Failed`.
    pub fn finish_loading(
        &mut self,
        id: DocumentId,
        result: Result<(), LoadFailure>,
    ) -> Result<(), StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if document.load_state() != LoadState::Loading {
            return Err(StateError::InvalidLoadTransition(id));
        }
        document.set_load(match result {
            Ok(()) => LoadState::Ready,
            Err(failure) => LoadState::Failed(failure),
        });
        Ok(())
    }

    /// Recupera um documento que falhou: `Failed → Loading`.
    pub fn retry_loading(&mut self, id: DocumentId) -> Result<(), StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if !matches!(document.load_state(), LoadState::Failed(_)) {
            return Err(StateError::InvalidLoadTransition(id));
        }
        document.set_load(LoadState::Loading);
        Ok(())
    }

    /// Torna ativo um documento aberto.
    pub fn activate(&mut self, id: DocumentId) -> Result<(), StateError> {
        self.ensure_open()?;
        self.document_mut(id)?;
        self.active = Some(id);
        Ok(())
    }

    /// Registra uma edição e devolve a nova revisão. Exige documento `Ready`.
    pub fn record_edit(&mut self, id: DocumentId) -> Result<u64, StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if !document.is_ready() {
            return Err(StateError::DocumentNotReady(id));
        }
        Ok(document.record_edit())
    }

    /// Confirma que o conteúdo da revisão informada foi salvo.
    ///
    /// Edições feitas depois dessa revisão continuam não salvas. Uma confirmação
    /// mais antiga que a última registrada é ignorada.
    pub fn mark_saved(&mut self, id: DocumentId, revision: u64) -> Result<(), StateError> {
        self.ensure_open()?;
        let document = self.document_mut(id)?;
        if !document.is_ready() {
            return Err(StateError::DocumentNotReady(id));
        }
        if revision > document.revision() {
            return Err(StateError::FutureRevision(id));
        }
        document.mark_saved(revision);
        Ok(())
    }

    /// Pede o fechamento de um documento.
    ///
    /// Fecha imediatamente se não houver alterações não salvas. Caso contrário,
    /// devolve uma confirmação que substitui qualquer pedido anterior.
    pub fn request_close(&mut self, id: DocumentId) -> Result<Request, StateError> {
        self.ensure_open()?;
        self.document_mut(id)?;
        self.request(DestructiveAction::CloseDocument(id))
    }

    /// Pede o encerramento da aplicação.
    pub fn request_quit(&mut self) -> Result<Request, StateError> {
        self.ensure_open()?;
        self.request(DestructiveAction::Quit)
    }

    /// Responde à confirmação pendente.
    ///
    /// `Discard` executa a ação somente se os documentos afetados continuarem
    /// como estavam quando o pedido foi criado. Se algo mudou, a confirmação é
    /// descartada e o chamador deve pedir de novo.
    pub fn confirm(
        &mut self,
        token: ConfirmationToken,
        decision: Decision,
    ) -> Result<Request, StateError> {
        self.ensure_open()?;
        let Some(pending) = self
            .pending
            .take_if(|pending| pending.confirmation.token == token)
        else {
            return Err(StateError::NoPendingConfirmation);
        };

        if decision == Decision::Cancel {
            return Ok(Request::Cancelled);
        }
        let action = pending.confirmation.action;
        if self.revisions_at_risk(action) != pending.revisions {
            return Err(StateError::StaleConfirmation);
        }
        self.execute(action);
        Ok(Request::Completed)
    }

    fn request(&mut self, action: DestructiveAction) -> Result<Request, StateError> {
        let revisions = self.revisions_at_risk(action);
        if revisions.is_empty() {
            self.pending = None;
            self.execute(action);
            return Ok(Request::Completed);
        }
        self.last_token += 1;
        let confirmation = Confirmation {
            token: ConfirmationToken(self.last_token),
            action,
            affected: revisions.iter().map(|(id, _)| *id).collect(),
        };
        self.pending = Some(Pending {
            confirmation: confirmation.clone(),
            revisions,
        });
        Ok(Request::NeedsConfirmation(confirmation))
    }

    /// Revisões que a ação descartaria. Um documento já fechado não tem revisões em risco.
    fn revisions_at_risk(&self, action: DestructiveAction) -> Vec<(DocumentId, u64)> {
        let at_risk = |document: &DocumentState| {
            document
                .is_modified()
                .then(|| (document.id(), document.revision()))
        };
        match action {
            DestructiveAction::CloseDocument(id) => {
                self.document(id).and_then(at_risk).into_iter().collect()
            }
            DestructiveAction::Quit => self.documents.iter().filter_map(at_risk).collect(),
        }
    }

    fn execute(&mut self, action: DestructiveAction) {
        match action {
            DestructiveAction::CloseDocument(id) => self.remove(id),
            DestructiveAction::Quit => self.close_all(),
        }
    }

    fn close_all(&mut self) {
        self.documents.clear();
        self.active = None;
        self.pending = None;
        self.lifecycle = Lifecycle::Closed;
    }

    fn push(&mut self, document: DocumentState) {
        self.active = Some(document.id());
        self.documents.push(document);
    }

    /// Remove um documento e escolhe o vizinho seguinte, ou o anterior, como ativo.
    fn remove(&mut self, id: DocumentId) {
        let Some(index) = self.documents.iter().position(|d| d.id() == id) else {
            return;
        };
        self.documents.remove(index);
        if self.active == Some(id) {
            self.active = self
                .documents
                .get(index)
                .or_else(|| self.documents.last())
                .map(DocumentState::id);
        }
    }

    fn ensure_open(&self) -> Result<(), StateError> {
        match self.lifecycle {
            Lifecycle::Closed => Err(StateError::Closed),
            Lifecycle::Starting | Lifecycle::Running => Ok(()),
        }
    }

    fn document_mut(&mut self, id: DocumentId) -> Result<&mut DocumentState, StateError> {
        self.documents
            .iter_mut()
            .find(|document| document.id() == id)
            .ok_or(StateError::UnknownDocument(id))
    }

    pub(crate) fn push_restored(&mut self, path: PathBuf) -> DocumentId {
        let id = self.ids.next();
        self.documents.push(DocumentState::from_path(id, path));
        id
    }

    pub(crate) fn set_active_restored(&mut self, id: Option<DocumentId>) {
        self.active = id;
    }

    pub(crate) fn modes_mut(&mut self) -> &mut ModeState {
        &mut self.modes
    }
}
