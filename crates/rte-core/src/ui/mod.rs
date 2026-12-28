//! Interface lógica (Frente G): o que os frontends TUI e GUI apresentam, sem
//! desenhar nada.
//!
//! [`Interface`] guarda o estado próprio da interface (painéis escolhidos,
//! foco, grupos de editores, notificações, diálogos informativos, paleta e
//! explorador) e deriva do [`EditorState`] o restante (abas, status,
//! confirmações). O contrato de atualização é: depois de aplicar eventos e
//! comandos ao estado central, o frontend chama [`Interface::observe`] e em
//! seguida [`Interface::take_changes`] para saber o que redesenhar.

mod dialogs;
mod error;
mod explorer;
mod groups;
mod notifications;
mod palette;
mod panels;
mod status;

pub use dialogs::{Button, Dialog, DialogKind, DialogQueue, Response};
pub use error::UiError;
pub use explorer::{Entry, EntryKind, Explorer, Row};
pub use groups::{EditorGroups, Group, GroupId, Orientation, Synced};
pub use notifications::{Level, NOTIFICATION_LIMIT, Notification, NotificationId, Notifications};
pub use palette::{Palette, PaletteAction, PaletteItem, PaletteKind, ProjectFiles, fuzzy_score};
pub use panels::{Dock, PanelId, PanelInfo, PanelSelection};
pub use status::{Alignment, StatusItem, status_items};

use crate::{
    app::{ConfirmationToken, DocumentId, EditorState, ExternalChange, Lifecycle, LoadState, Tab},
    config::Preferences,
    modes::{Flag, FlagSet, Mode, Regions},
};
use std::path::PathBuf;

/// Parte da interface que precisa ser redesenhada (G.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Regiões e painéis visíveis.
    Layout,
    Focus,
    Tabs,
    /// Lista de documentos abertos e seus metadados.
    Documents,
    Notifications,
    Dialog,
    Status,
    Palette,
    Explorer,
}

impl Flag for Part {
    const ALL: &'static [Self] = &[
        Self::Layout,
        Self::Focus,
        Self::Tabs,
        Self::Documents,
        Self::Notifications,
        Self::Dialog,
        Self::Status,
        Self::Palette,
        Self::Explorer,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Conjunto de partes alteradas desde a última consulta.
pub type Changes = FlagSet<Part>;

/// Destino do foco do teclado (G.03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Editor,
    Panel(PanelId),
    /// A paleta aberta recebe o teclado.
    Palette,
    /// Um diálogo bloqueia o resto da interface.
    Dialog,
}

/// Documento aberto como a interface o apresenta (G.11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentView {
    pub id: DocumentId,
    pub title: String,
    pub path: Option<PathBuf>,
    pub active: bool,
    pub pinned: bool,
    pub modified: bool,
    pub read_only: bool,
    pub load: LoadState,
    pub external: Option<ExternalChange>,
    /// Grupos de editores que exibem o documento.
    pub groups: Vec<GroupId>,
}

/// Recorte do estado central usado para detectar mudanças.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Observed {
    lifecycle: Lifecycle,
    mode: Mode,
    regions: Regions,
    tabs: Vec<Tab>,
    recent: Vec<PathBuf>,
    pending: Option<ConfirmationToken>,
}

impl Observed {
    fn of(state: &EditorState) -> Self {
        Self {
            lifecycle: state.lifecycle(),
            mode: state.mode(),
            regions: state.modes().visible_regions(state.mode()),
            tabs: state.tabs(),
            recent: state.recent().to_vec(),
            pending: state.pending_confirmation().map(|c| c.token),
        }
    }
}

/// Estado da interface lógica.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    panels: PanelSelection,
    focus: Focus,
    groups: EditorGroups,
    notifications: Notifications,
    dialogs: DialogQueue,
    palette: Option<Palette>,
    explorer: Option<Explorer>,
    observed: Option<Observed>,
    changes: Changes,
}

impl Default for Interface {
    fn default() -> Self {
        Self {
            panels: PanelSelection::default(),
            focus: Focus::Editor,
            groups: EditorGroups::default(),
            notifications: Notifications::default(),
            dialogs: DialogQueue::default(),
            palette: None,
            explorer: None,
            observed: None,
            // Na primeira consulta tudo precisa ser desenhado.
            changes: Changes::all(),
        }
    }
}

impl Interface {
    pub fn new() -> Self {
        Self::default()
    }

    // --- Contrato de atualização (G.12) ---

    /// Compara o estado central com a última observação, ajusta grupos e
    /// foco, e registra as partes afetadas. Deve ser chamada depois de cada
    /// lote de eventos ou comandos.
    pub fn observe(&mut self, state: &EditorState) {
        let now = Observed::of(state);
        let mut changes = Changes::empty();
        match &self.observed {
            None => changes = Changes::all(),
            Some(before) => {
                if before.lifecycle != now.lifecycle {
                    changes = Changes::all();
                }
                if before.mode != now.mode || before.regions != now.regions {
                    changes = changes.union(Changes::of(&[Part::Layout, Part::Status]));
                }
                if before.tabs != now.tabs {
                    changes = changes.union(Changes::of(&[
                        Part::Tabs,
                        Part::Documents,
                        Part::Status,
                        Part::Explorer,
                    ]));
                }
                if before.pending != now.pending {
                    changes = changes.union(Changes::of(&[Part::Dialog, Part::Focus]));
                }
            }
        }
        // Arquivos e comandos da paleta dependem do estado central.
        if self.palette.is_some()
            && (!changes.is_empty()
                || self
                    .observed
                    .as_ref()
                    .is_some_and(|before| before.recent != now.recent))
        {
            changes = changes.with(Part::Palette);
        }
        let synced = self.groups.sync(state);
        if synced.tabs {
            changes = changes.union(Changes::of(&[Part::Tabs, Part::Documents]));
        }
        if synced.layout {
            changes = changes.union(Changes::of(&[Part::Layout, Part::Focus, Part::Tabs]));
        }
        if let Focus::Panel(panel) = self.focus
            && !self.panels.is_visible(panel, state)
        {
            self.focus = Focus::Editor;
            changes = changes.with(Part::Focus);
        }
        self.observed = Some(now);
        self.mark(changes);
    }

    /// Partes alteradas desde a última chamada; o conjunto é esvaziado.
    pub fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    fn mark(&mut self, changes: Changes) {
        self.changes = self.changes.union(changes);
    }

    // --- Painéis e foco (G.02 a G.04) ---

    pub fn panels(&self) -> &PanelSelection {
        &self.panels
    }

    /// Painel visível em cada área, na ordem lateral, ferramentas, inferior.
    pub fn visible_panels(&self, state: &EditorState) -> Vec<PanelId> {
        Dock::ALL
            .into_iter()
            .filter_map(|dock| self.panels.visible(dock, state))
            .collect()
    }

    /// Mostra um painel: escolhe-o na sua área, torna a região visível no modo
    /// corrente e passa o foco a ele.
    pub fn show_panel(&mut self, panel: PanelId, state: &mut EditorState) -> Result<(), UiError> {
        if !panel.available_in(state.mode()) {
            return Err(UiError::PanelUnavailable(panel));
        }
        state.set_region_visible(panel.info().dock.region(), true)?;
        self.panels.choose(panel);
        self.focus = Focus::Panel(panel);
        self.mark(Changes::of(&[Part::Layout, Part::Focus]));
        Ok(())
    }

    /// Oculta a área de um painel no modo corrente. O foco volta ao editor se
    /// estava nela.
    pub fn hide_dock(&mut self, dock: Dock, state: &mut EditorState) -> Result<(), UiError> {
        state.set_region_visible(dock.region(), false)?;
        if let Focus::Panel(panel) = self.focus
            && panel.info().dock == dock
        {
            self.focus = Focus::Editor;
        }
        self.mark(Changes::of(&[Part::Layout, Part::Focus]));
        Ok(())
    }

    /// Mostra o painel, ou oculta a área se ele já está visível.
    pub fn toggle_panel(&mut self, panel: PanelId, state: &mut EditorState) -> Result<(), UiError> {
        if self.panels.is_visible(panel, state) {
            self.hide_dock(panel.info().dock, state)
        } else {
            self.show_panel(panel, state)
        }
    }

    /// Foco efetivo: diálogo, depois paleta, depois o foco escolhido.
    pub fn focus(&self, state: &EditorState) -> Focus {
        if self.dialogs.current(state).is_some() {
            Focus::Dialog
        } else if self.palette.is_some() {
            Focus::Palette
        } else {
            self.focus
        }
    }

    pub fn focus_editor(&mut self) {
        if self.focus != Focus::Editor {
            self.focus = Focus::Editor;
            self.mark(Changes::of(&[Part::Focus]));
        }
    }

    /// Passa o foco a um painel visível.
    pub fn focus_panel(&mut self, panel: PanelId, state: &EditorState) -> Result<(), UiError> {
        if !self.panels.is_visible(panel, state) {
            return Err(UiError::PanelHidden(panel));
        }
        if self.focus != Focus::Panel(panel) {
            self.focus = Focus::Panel(panel);
            self.mark(Changes::of(&[Part::Focus]));
        }
        Ok(())
    }

    /// Último painel que recebeu o foco, se ainda estiver visível (G.04).
    pub fn active_panel(&self, state: &EditorState) -> Option<PanelId> {
        match self.focus {
            Focus::Panel(panel) if self.panels.is_visible(panel, state) => Some(panel),
            _ => None,
        }
    }

    // --- Grupos e abas (G.05) ---

    pub fn groups(&self) -> &EditorGroups {
        &self.groups
    }

    /// Divide o grupo ativo e foca o editor.
    pub fn split(&mut self, orientation: Orientation) -> GroupId {
        let id = self.groups.split(orientation);
        self.focus = Focus::Editor;
        self.mark(Changes::of(&[Part::Layout, Part::Tabs, Part::Focus]));
        id
    }

    /// Torna um grupo ativo e, se ele tiver documento ativo, ativa-o também
    /// no estado central.
    pub fn focus_group(&mut self, id: GroupId, state: &mut EditorState) -> Result<(), UiError> {
        let group = self.groups.group(id).ok_or(UiError::UnknownGroup(id))?;
        if let Some(document) = group.active() {
            state.activate(document)?;
        }
        self.groups.focus(id).expect("grupo validado acima");
        self.focus = Focus::Editor;
        self.mark(Changes::of(&[Part::Tabs, Part::Focus, Part::Status]));
        Ok(())
    }

    /// Mostra um documento aberto num grupo e o ativa.
    pub fn show_in_group(
        &mut self,
        document: DocumentId,
        id: GroupId,
        state: &mut EditorState,
    ) -> Result<(), UiError> {
        self.groups.group(id).ok_or(UiError::UnknownGroup(id))?;
        state.activate(document)?;
        self.groups
            .show(document, id, state)
            .expect("validado acima");
        self.mark(Changes::of(&[
            Part::Tabs,
            Part::Documents,
            Part::Focus,
            Part::Status,
        ]));
        Ok(())
    }

    /// Move um documento entre grupos.
    pub fn move_to_group(
        &mut self,
        document: DocumentId,
        from: GroupId,
        to: GroupId,
        state: &EditorState,
    ) -> Result<(), UiError> {
        for id in [from, to] {
            self.groups.group(id).ok_or(UiError::UnknownGroup(id))?;
        }
        self.groups
            .move_document(document, from, to, state)
            .ok_or(UiError::NotInGroup(document, from))?;
        self.mark(Changes::of(&[Part::Layout, Part::Tabs, Part::Documents]));
        Ok(())
    }

    /// Fecha um grupo; seus documentos exclusivos vão para o vizinho.
    pub fn close_group(&mut self, id: GroupId) -> Result<(), UiError> {
        self.groups.group(id).ok_or(UiError::UnknownGroup(id))?;
        self.groups.close(id).ok_or(UiError::LastGroup)?;
        self.mark(Changes::of(&[Part::Layout, Part::Tabs, Part::Documents]));
        Ok(())
    }

    /// Abas de um grupo, na ordem global.
    pub fn tabs(&self, id: GroupId, state: &EditorState) -> Option<Vec<Tab>> {
        self.groups.tabs(id, state)
    }

    // --- Modelo de documentos (G.11) ---

    pub fn documents(&self, state: &EditorState) -> Vec<DocumentView> {
        state
            .tabs()
            .into_iter()
            .map(|tab| DocumentView {
                id: tab.id,
                path: state
                    .document(tab.id)
                    .and_then(|d| d.path())
                    .map(PathBuf::from),
                groups: self.groups.containing(tab.id),
                title: tab.title,
                active: tab.active,
                pinned: tab.pinned,
                modified: tab.modified,
                read_only: tab.read_only,
                load: tab.load,
                external: tab.external,
            })
            .collect()
    }

    // --- Notificações (G.06) ---

    pub fn notifications(&self) -> &Notifications {
        &self.notifications
    }

    pub fn notify(&mut self, level: Level, message: impl Into<String>) -> NotificationId {
        self.mark(Changes::of(&[Part::Notifications, Part::Status]));
        self.notifications.push(level, message)
    }

    /// Avisos para problemas da configuração resolvida.
    pub fn notify_settings_issues(&mut self, issues: &[crate::config::Issue]) {
        if !issues.is_empty() {
            self.notifications.push_settings_issues(issues);
            self.mark(Changes::of(&[Part::Notifications, Part::Status]));
        }
    }

    pub fn dismiss(&mut self, id: NotificationId) -> bool {
        let removed = self.notifications.dismiss(id);
        if removed {
            self.mark(Changes::of(&[Part::Notifications, Part::Status]));
        }
        removed
    }

    // --- Diálogos (G.07) ---

    /// Diálogo a apresentar: a confirmação pendente do estado vem antes das
    /// mensagens da fila.
    pub fn dialog(&self, state: &EditorState) -> Option<Dialog> {
        self.dialogs.current(state)
    }

    /// Enfileira uma mensagem informativa.
    pub fn show_message(&mut self, title: impl Into<String>, message: impl Into<String>) {
        self.dialogs.push(Dialog::message(title, message));
        self.mark(Changes::of(&[Part::Dialog, Part::Focus]));
    }

    /// Fecha a mensagem informativa da frente da fila. Confirmações são
    /// respondidas pelo estado central (`EditorState::confirm`).
    pub fn acknowledge_message(&mut self, state: &EditorState) -> Result<(), UiError> {
        if state.pending_confirmation().is_some() || !self.dialogs.acknowledge() {
            return Err(UiError::NoMessage);
        }
        self.mark(Changes::of(&[Part::Dialog, Part::Focus]));
        Ok(())
    }

    // --- Status (G.08) ---

    pub fn status(&self, state: &EditorState, preferences: &Preferences) -> Vec<StatusItem> {
        status_items(state, preferences, &self.notifications)
    }

    // --- Paleta (G.09) ---

    pub fn palette(&self) -> Option<&Palette> {
        self.palette.as_ref()
    }

    /// Abre a paleta com uma consulta inicial, como `">"` para comandos.
    pub fn open_palette(&mut self, query: impl Into<String>) {
        self.palette = Some(Palette::with_query(query));
        self.mark(Changes::of(&[Part::Palette, Part::Focus]));
    }

    /// Altera a paleta aberta. Devolve `None` se ela está fechada.
    pub fn palette_mut(&mut self) -> Option<&mut Palette> {
        self.changes = self.changes.with(Part::Palette);
        self.palette.as_mut()
    }

    pub fn close_palette(&mut self) {
        if self.palette.take().is_some() {
            self.mark(Changes::of(&[Part::Palette, Part::Focus]));
        }
    }

    // --- Explorador (G.10) ---

    pub fn explorer(&self) -> Option<&Explorer> {
        self.explorer.as_ref()
    }

    pub fn set_explorer(&mut self, explorer: Option<Explorer>) {
        self.explorer = explorer;
        self.mark(Changes::of(&[Part::Explorer]));
    }

    /// Altera o explorador. Devolve `None` se não há explorador.
    pub fn explorer_mut(&mut self) -> Option<&mut Explorer> {
        self.changes = self.changes.with(Part::Explorer);
        self.explorer.as_mut()
    }
}
