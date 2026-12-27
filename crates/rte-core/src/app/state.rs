//! Estado central da aplicação (B.02, B.03, B.06, B.08, B.09, C.06, E.05, E.06,
//! E.07 e E.10).

use super::{
    document::{DocumentState, LoadFailure, LoadState},
    ids::{DocumentId, DocumentIds, SessionId},
    path,
};
use crate::{
    app::StateError,
    modes::{Mode, ModeState, ModeSwitch, Region},
};
use std::path::{Path, PathBuf};

/// Quantidade de caminhos guardados na lista de recentes.
pub const RECENT_LIMIT: usize = 20;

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
    /// Fecha os demais documentos não fixados.
    CloseOthers(DocumentId),
    /// Fecha todos os documentos não fixados.
    CloseAll,
    /// Descarta o conteúdo local e lê o arquivo de novo.
    Reload(DocumentId),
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
    last_untitled: u32,
    recent: Vec<PathBuf>,
    activation: Vec<DocumentId>,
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
            last_untitled: 0,
            recent: Vec::new(),
            activation: Vec::new(),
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

    /// Documentos abertos, na ordem das abas.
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

    /// Documentos abertos do mais recentemente ativado ao menos (E.07).
    pub fn recently_active(&self) -> &[DocumentId] {
        &self.activation
    }

    /// Caminhos abertos recentemente nesta sessão, do mais novo ao mais antigo,
    /// sem repetição (E.06). A lista fica só em memória e guarda até
    /// [`RECENT_LIMIT`] caminhos; documentos sem nome não entram.
    pub fn recent(&self) -> &[PathBuf] {
        &self.recent
    }

    /// Restaura a lista de recentes lida de uma sessão anterior, na ordem dada.
    /// Caminhos repetidos ficam só na primeira posição e a lista é cortada em
    /// [`RECENT_LIMIT`].
    pub fn restore_recent(&mut self, paths: impl IntoIterator<Item = PathBuf>) {
        self.recent.clear();
        for path in paths {
            let key = path::normalize(&path);
            if !self
                .recent
                .iter()
                .any(|other| path::normalize(other) == key)
            {
                self.recent.push(path);
            }
        }
        self.recent.truncate(RECENT_LIMIT);
    }

    /// Documento aberto para o mesmo caminho normalizado, se houver (E.05).
    pub fn find_path(&self, path: &Path) -> Option<DocumentId> {
        let key = path::normalize(path);
        self.documents
            .iter()
            .find(|document| document.key() == Some(key.as_path()))
            .map(DocumentState::id)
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

    /// Abre um documento sem nome, vazio e pronto, e o torna ativo (E.03).
    pub fn open_untitled(&mut self) -> Result<DocumentId, StateError> {
        self.ensure_open()?;
        let id = self.ids.next();
        self.last_untitled += 1;
        self.push(DocumentState::untitled(id, self.last_untitled));
        Ok(id)
    }

    /// Registra a abertura de um caminho, em `Loading`, e o torna ativo.
    ///
    /// Se o mesmo caminho normalizado já estiver aberto, ativa o documento
    /// existente e devolve seu identificador, sem criar outro (E.05). O estado não
    /// acessa o sistema de arquivos: o carregamento é feito por
    /// [`EditorState::load`] ou informado com [`EditorState::finish_loading`].
    pub fn open_path(&mut self, path: impl Into<PathBuf>) -> Result<DocumentId, StateError> {
        self.ensure_open()?;
        let path = path.into();
        if let Some(existing) = self.find_path(&path) {
            self.touch(existing);
            self.remember(&path);
            return Ok(existing);
        }
        let id = self.ids.next();
        self.remember(&path);
        self.push(DocumentState::from_path(id, path));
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
        self.touch(id);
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

    /// Pede o fechamento dos demais documentos não fixados (E.10).
    pub fn request_close_others(&mut self, id: DocumentId) -> Result<Request, StateError> {
        self.ensure_open()?;
        self.document_mut(id)?;
        self.request(DestructiveAction::CloseOthers(id))
    }

    /// Pede o fechamento de todos os documentos não fixados (E.10).
    pub fn request_close_all(&mut self) -> Result<Request, StateError> {
        self.ensure_open()?;
        self.request(DestructiveAction::CloseAll)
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
        let reload_obsolete = match action {
            DestructiveAction::Reload(id) => self
                .document(id)
                .is_none_or(|document| document.external_change().is_none()),
            _ => false,
        };
        if reload_obsolete || self.revisions_at_risk(action) != pending.revisions {
            return Err(StateError::StaleConfirmation);
        }
        self.execute(action);
        Ok(Request::Completed)
    }

    pub(crate) fn request(&mut self, action: DestructiveAction) -> Result<Request, StateError> {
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
            DestructiveAction::CloseDocument(id) | DestructiveAction::Reload(id) => {
                self.document(id).and_then(at_risk).into_iter().collect()
            }
            DestructiveAction::CloseOthers(_) | DestructiveAction::CloseAll => self
                .closing(action)
                .iter()
                .filter_map(|&id| self.document(id).and_then(at_risk))
                .collect(),
            DestructiveAction::Quit => self.documents.iter().filter_map(at_risk).collect(),
        }
    }

    /// Documentos que uma ação de fechamento em lote fecharia.
    fn closing(&self, action: DestructiveAction) -> Vec<DocumentId> {
        let keep = match action {
            DestructiveAction::CloseOthers(id) => Some(id),
            _ => None,
        };
        self.documents
            .iter()
            .filter(|document| !document.is_pinned() && Some(document.id()) != keep)
            .map(DocumentState::id)
            .collect()
    }

    fn execute(&mut self, action: DestructiveAction) {
        match action {
            DestructiveAction::CloseDocument(id) => self.remove(id),
            DestructiveAction::CloseOthers(_) | DestructiveAction::CloseAll => {
                for id in self.closing(action) {
                    self.remove(id);
                }
            }
            DestructiveAction::Reload(id) => {
                if let Some(document) = self.documents.iter_mut().find(|d| d.id() == id) {
                    document.discard_changes();
                    document.set_external(None);
                    document.set_load(LoadState::Loading);
                }
            }
            DestructiveAction::Quit => self.close_all(),
        }
    }

    fn close_all(&mut self) {
        self.documents.clear();
        self.activation.clear();
        self.active = None;
        self.pending = None;
        self.lifecycle = Lifecycle::Closed;
    }

    fn push(&mut self, document: DocumentState) {
        let id = document.id();
        self.documents.push(document);
        self.touch(id);
    }

    /// Torna o documento ativo e o coloca no topo da ordem de ativação.
    fn touch(&mut self, id: DocumentId) {
        self.active = Some(id);
        self.activation.retain(|&other| other != id);
        self.activation.insert(0, id);
    }

    /// Coloca o caminho no topo da lista de recentes.
    fn remember(&mut self, path: &Path) {
        let key = path::normalize(path);
        self.recent.retain(|other| path::normalize(other) != key);
        self.recent.insert(0, path.to_path_buf());
        self.recent.truncate(RECENT_LIMIT);
    }

    /// Remove um documento e escolhe o vizinho seguinte, ou o anterior, como ativo.
    fn remove(&mut self, id: DocumentId) {
        let Some(index) = self.documents.iter().position(|d| d.id() == id) else {
            return;
        };
        self.documents.remove(index);
        self.activation.retain(|&other| other != id);
        if self.active == Some(id) {
            self.active = None;
            let next = self
                .documents
                .get(index)
                .or_else(|| self.documents.last())
                .map(DocumentState::id);
            if let Some(next) = next {
                self.touch(next);
            }
        }
    }

    pub(crate) fn ensure_open(&self) -> Result<(), StateError> {
        match self.lifecycle {
            Lifecycle::Closed => Err(StateError::Closed),
            Lifecycle::Starting | Lifecycle::Running => Ok(()),
        }
    }

    pub(crate) fn document_mut(
        &mut self,
        id: DocumentId,
    ) -> Result<&mut DocumentState, StateError> {
        self.documents
            .iter_mut()
            .find(|document| document.id() == id)
            .ok_or(StateError::UnknownDocument(id))
    }

    pub(crate) fn push_restored(&mut self, path: PathBuf) -> DocumentId {
        if let Some(existing) = self.find_path(&path) {
            return existing;
        }
        let id = self.ids.next();
        self.documents.push(DocumentState::from_path(id, path));
        self.activation.push(id);
        id
    }

    pub(crate) fn set_active_restored(&mut self, id: Option<DocumentId>) {
        if let Some(id) = id {
            self.touch(id);
        }
    }

    pub(crate) fn documents_mut(&mut self) -> &mut Vec<DocumentState> {
        &mut self.documents
    }

    pub(crate) fn modes_mut(&mut self) -> &mut ModeState {
        &mut self.modes
    }
}
