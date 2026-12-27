//! Frontend de terminal (Frente K).
//!
//! [`Viewer`] implementa a `View` do `rats-runtime` e é conduzida pelo laço do
//! `rats-terminal`, que abre a tela alternativa e a restaura ao sair, inclusive
//! em pânico. Nesta etapa o editor mostra e navega pelos documentos: abas,
//! explorador, texto com números de linha, cursor, seleção, barra de status e
//! avisos. Editar texto chega na etapa seguinte.

pub mod keys;
mod render;
pub mod text;

use crate::{
    documents::Texts,
    platform::{
        Directories, FsStore,
        external::ExternalChecks,
        session_file::{save_recent, save_session},
        startup::{self, Opened},
        workspace::list_children,
    },
};
use keys::{Action, Motion};
use rats_core::{AppInfo, Application as CoreApplication, Update};
use rats_input::{Event as Input, KeyState, Mouse};
use rats_runtime::{Event, Runtime, View};
use rats_theme::Theme;
use rats_widgets::ColorDepth;
use rte_core::{
    app::{
        Application, ConfirmationToken, Decision, DocumentId, IDENTITY, Lifecycle, LoadState,
        SessionSnapshot,
    },
    commands::{CommandRegistry, Invocation, Outcome, ids},
    security::AccessPolicy,
    ui::{Explorer, Focus, Interface, Level, NotificationId, PanelId},
};
use std::{
    cell::Cell,
    collections::HashMap,
    io::{self, IsTerminal},
    num::NonZeroUsize,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Tempo que um aviso que não é erro fica na linha de avisos.
const NOTICE_DURATION: Duration = Duration::from_secs(5);

/// O terminal pode receber a interface: entrada e saída interativas.
pub fn available() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// Conduz o visualizador até o usuário sair.
pub fn run(viewer: Viewer) -> io::Result<()> {
    let capacity = NonZeroUsize::new(16).expect("capacidade positiva");
    let (runtime, _sender) = Runtime::new(viewer, Duration::from_millis(500), capacity);
    rats_terminal::run(runtime)
}

/// Pedido de confirmação mostrado na linha de avisos.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Pending {
    token: ConfirmationToken,
    /// Repetir o comando confirma o descarte.
    command: Invocation,
}

/// Estado do frontend de terminal.
pub struct Viewer {
    pub app: Application,
    pub texts: Texts,
    store: FsStore,
    interface: Interface,
    commands: CommandRegistry,
    access: AccessPolicy,
    checks: ExternalChecks,
    dirs: Option<Directories>,
    root: Option<PathBuf>,
    theme: Theme,
    depth: ColorDepth,
    /// Primeira linha visível e primeira coluna visível de cada documento.
    scroll: HashMap<DocumentId, (usize, usize)>,
    /// Linhas e colunas da área de texto no último desenho.
    viewport: Cell<(usize, usize)>,
    pending: Option<Pending>,
    message: Option<String>,
    /// Sessão capturada antes de sair, que fecha os documentos.
    closing: Option<SessionSnapshot>,
    /// Entradas já listadas do explorador e as pastas listadas: cada pasta é
    /// lida quando é expandida pela primeira vez.
    entries: Vec<rte_core::ui::Entry>,
    /// Largura do corpo no último desenho, para saber se o explorador cabe.
    pub(crate) body_width: Cell<u16>,
    /// Notificação na linha de avisos e desde quando.
    notice_since: Option<(NotificationId, Instant)>,
}

impl Viewer {
    /// Monta o visualizador com a aplicação já iniciada e os textos carregados.
    pub fn new(
        app: Application,
        texts: Texts,
        root: Option<PathBuf>,
        dirs: Option<Directories>,
    ) -> Self {
        let access = startup::access_policy(&app, root.as_deref());
        let mut interface = Interface::new();
        if let Some(root) = &root {
            interface.set_explorer(Some(Explorer::new(root.clone())));
        }
        let mut viewer = Self {
            app,
            texts,
            store: FsStore::new(),
            interface,
            commands: CommandRegistry::builtin(),
            access,
            checks: ExternalChecks::default(),
            dirs,
            root,
            theme: Theme::original(),
            depth: ColorDepth::detect(
                std::env::var("COLORTERM").ok().as_deref(),
                std::env::var("TERM").ok().as_deref(),
            ),
            scroll: HashMap::new(),
            viewport: Cell::new((20, 80)),
            pending: None,
            message: None,
            closing: None,
            entries: Vec::new(),
            body_width: Cell::new(u16::MAX),
            notice_since: None,
        };
        viewer.list_directory(PathBuf::new());
        viewer.report_startup();
        viewer.interface.observe(&viewer.app.state);
        viewer
    }

    /// Avisa os documentos da sessão ou do CLI que não abriram.
    fn report_startup(&mut self) {
        let documents: Vec<_> = self
            .app
            .state
            .documents()
            .iter()
            .map(|document| (document.id(), document.load_state()))
            .collect();
        for (id, load) in documents {
            let name = self.name(id);
            match load {
                LoadState::Failed(_) => {
                    self.interface
                        .notify(Level::Error, format!("Não foi possível abrir {name}."));
                }
                LoadState::Loading => {
                    self.interface.notify(
                        Level::Warning,
                        format!("{name} precisa de confirmação para abrir (arquivo grande ou fora do projeto)."),
                    );
                }
                LoadState::Ready => {}
            }
        }
    }

    /// Profundidade de cor usada no desenho (testes usam cores reais).
    pub fn set_color_depth(&mut self, depth: ColorDepth) {
        self.depth = depth;
    }

    pub fn interface(&self) -> &Interface {
        &self.interface
    }

    fn handle(&mut self, input: Input) -> Update {
        match input {
            Input::Key(chord, state @ (KeyState::Press | KeyState::Repeat)) => {
                match keys::classic(chord) {
                    // Comandos só no toque: segurar Ctrl+Q não pode confirmar
                    // o descarte que o primeiro toque pediu.
                    Some(Action::Command(_)) if state == KeyState::Repeat => {}
                    Some(action) => self.act(action),
                    None => {}
                }
                Update::Draw
            }
            Input::Mouse {
                action: Mouse::Scroll { vertical, .. },
                ..
            } => {
                self.scroll_by(-isize::from(vertical) * 3);
                Update::Draw
            }
            Input::Focus(true) => {
                self.check_external(true);
                Update::Draw
            }
            Input::Resize { .. } => Update::Draw,
            _ => Update::Idle,
        }
    }

    fn act(&mut self, action: Action) {
        self.message = None;
        // A confirmação vale só para o atalho seguinte: qualquer outra ação a
        // cancela, para o aviso nunca sumir com o descarte ainda armado.
        if !matches!(action, Action::Command(_)) {
            let had_pending = self.pending.is_some();
            self.cancel_pending();
            if had_pending && matches!(action, Action::Escape) {
                return;
            }
        }
        // Explorador sem espaço na tela não fica com o foco.
        if !self.explorer_fits()
            && matches!(
                self.interface.focus(&self.app.state),
                Focus::Panel(PanelId::Explorer)
            )
        {
            self.interface.focus_editor();
        }
        match action {
            Action::Command(invocation) => self.command(invocation),
            Action::Move { motion, extend } => self.motion(motion, extend),
            Action::ToggleExplorerFocus => self.toggle_explorer(),
            Action::Escape => {
                if let Some(last) = self.interface.notifications().items().last() {
                    let id = last.id;
                    self.interface.dismiss(id);
                }
                self.interface.focus_editor();
            }
            Action::Enter => self.explorer_enter(),
        }
    }

    /// O explorador cabe na largura desenhada por último.
    fn explorer_fits(&self) -> bool {
        render::explorer_fits(self.body_width.get())
    }

    /// Notificações que não são erro somem sozinhas depois de alguns segundos.
    fn expire_notice(&mut self) -> bool {
        let Some(last) = self.interface.notifications().items().last() else {
            self.notice_since = None;
            return false;
        };
        let id = last.id;
        if last.level == Level::Error {
            return false;
        }
        match self.notice_since {
            Some((shown, since)) if shown == id => {
                if since.elapsed() >= NOTICE_DURATION {
                    self.interface.dismiss(id);
                    self.notice_since = None;
                    return true;
                }
                false
            }
            _ => {
                self.notice_since = Some((id, Instant::now()));
                false
            }
        }
    }

    fn command(&mut self, invocation: Invocation) {
        // Repetir o atalho confirma o descarte pedido.
        if let Some(pending) = self.pending.take() {
            if pending.command == invocation {
                let snapshot = self.app.state.snapshot();
                match self.app.state.confirm(pending.token, Decision::Discard) {
                    Ok(_) => self.after_closed(snapshot),
                    Err(error) => self.message = Some(error.to_string()),
                }
                return;
            }
            let _ = self.app.state.confirm(pending.token, Decision::Cancel);
        }
        let snapshot = (invocation.id == ids::QUIT).then(|| self.app.state.snapshot());
        match self
            .commands
            .execute(&mut self.app.state, invocation.clone())
        {
            Ok(executed) => match executed.outcome {
                Outcome::NeedsConfirmation(confirmation) => {
                    self.message = Some(format!(
                        "{} documento(s) com alterações não salvas. Repita o atalho para descartar ou Esc para cancelar.",
                        confirmation.affected.len()
                    ));
                    self.pending = Some(Pending {
                        token: confirmation.token,
                        command: invocation,
                    });
                }
                Outcome::Opened(_) => self.load_pending(),
                _ => {}
            },
            Err(error) => self.message = Some(error.to_string()),
        }
        if let Some(snapshot) = snapshot {
            self.after_closed(snapshot);
        }
        self.texts.retain_ready(&self.app.state);
    }

    fn cancel_pending(&mut self) {
        if let Some(pending) = self.pending.take() {
            let _ = self.app.state.confirm(pending.token, Decision::Cancel);
        }
    }

    /// Grava a sessão capturada antes de sair, quando a saída se concretizou.
    fn after_closed(&mut self, snapshot: SessionSnapshot) {
        if self.app.state.lifecycle() == Lifecycle::Closed && self.closing.is_none() {
            self.closing = Some(snapshot);
        }
        self.texts.retain_ready(&self.app.state);
    }

    fn motion(&mut self, motion: Motion, extend: bool) {
        if let Focus::Panel(PanelId::Explorer) = self.interface.focus(&self.app.state) {
            if let Some(explorer) = self.interface.explorer_mut() {
                match motion {
                    Motion::Up => explorer.move_selection(-1),
                    Motion::Down => explorer.move_selection(1),
                    Motion::PageUp => explorer.move_selection(-(self.viewport.get().0 as isize)),
                    Motion::PageDown => explorer.move_selection(self.viewport.get().0 as isize),
                    _ => {}
                }
            }
            return;
        }
        let Some(id) = self.app.state.active() else {
            return;
        };
        let page = self.viewport.get().0.max(1) as isize;
        let _ = self
            .texts
            .edit(&mut self.app.state, id, |editor| match motion {
                Motion::Left => editor.move_left(extend),
                Motion::Right => editor.move_right(extend),
                Motion::Up => editor.move_up(extend),
                Motion::Down => editor.move_down(extend),
                Motion::WordLeft => editor.move_word_left(extend),
                Motion::WordRight => editor.move_word_right(extend),
                Motion::LineStart => editor.move_line_start(extend),
                Motion::LineEnd => editor.move_line_end(extend),
                Motion::PageUp => editor.move_lines(-page, extend),
                Motion::PageDown => editor.move_lines(page, extend),
                Motion::DocumentStart => editor.move_document_start(extend),
                Motion::DocumentEnd => editor.move_document_end(extend),
            });
        self.follow_cursor(id);
    }

    /// Ajusta a rolagem para o cursor ficar visível.
    fn follow_cursor(&mut self, id: DocumentId) {
        let Some(text) = self.texts.get(id) else {
            return;
        };
        let buffer = text.editor.buffer();
        let head = text.editor.selection().head;
        let line = buffer.byte_to_line(head);
        let column = buffer.visual_column(head, text.editor.options().tab_width);
        let (rows, columns) = self.viewport.get();
        let (top, left) = self.scroll.get(&id).copied().unwrap_or_default();
        self.scroll.insert(
            id,
            (
                text::follow(top, line, rows),
                text::follow(left, column, columns),
            ),
        );
    }

    fn scroll_by(&mut self, lines: isize) {
        let Some(id) = self.app.state.active() else {
            return;
        };
        let total = self
            .texts
            .get(id)
            .map_or(0, |text| text.editor.buffer().len_lines());
        let entry = self.scroll.entry(id).or_default();
        entry.0 = entry
            .0
            .saturating_add_signed(lines)
            .min(total.saturating_sub(1));
    }

    fn toggle_explorer(&mut self) {
        if self.interface.explorer().is_none() {
            self.message = Some("Sem workspace: abra uma pasta ou um arquivo de projeto.".into());
            return;
        }
        let state = &mut self.app.state;
        match self.interface.focus(state) {
            Focus::Panel(PanelId::Explorer) => self.interface.focus_editor(),
            _ if !render::explorer_fits(self.body_width.get()) => {
                self.message = Some("O terminal está estreito demais para o explorador.".into());
            }
            _ => {
                let shown = self
                    .interface
                    .show_panel(PanelId::Explorer, state)
                    .and_then(|()| self.interface.focus_panel(PanelId::Explorer, state));
                if let Err(error) = shown {
                    self.message = Some(error.to_string());
                }
            }
        }
    }

    fn explorer_enter(&mut self) {
        if !matches!(
            self.interface.focus(&self.app.state),
            Focus::Panel(PanelId::Explorer)
        ) {
            return;
        }
        let (Some(root), Some(explorer)) = (self.root.clone(), self.interface.explorer_mut())
        else {
            return;
        };
        let Some(selected) = explorer.selected().map(PathBuf::from) else {
            return;
        };
        let path = root.join(&selected);
        if path.is_dir() {
            let expanding = !explorer.is_expanded(&selected);
            if expanding && !self.list_directory(selected.clone()) {
                return;
            }
            if let Some(explorer) = self.interface.explorer_mut() {
                explorer.toggle(&selected);
            }
            return;
        }
        match self.app.state.open_path(path) {
            Ok(_) => {
                self.load_pending();
                self.interface.focus_editor();
            }
            Err(error) => self.message = Some(error.to_string()),
        }
    }

    /// Lê (ou relê) os filhos de uma pasta do explorador. Devolve `false` se
    /// a pasta não pôde ser lida.
    fn list_directory(&mut self, relative: PathBuf) -> bool {
        let Some(root) = &self.root else {
            return false;
        };
        let children = match list_children(root, &relative) {
            Ok(children) => children,
            Err(_) => {
                self.interface
                    .notify(Level::Warning, "Não foi possível ler uma pasta do projeto.");
                return false;
            }
        };
        // Descendentes antigos saem junto: subpastas apagadas não deixam restos.
        self.entries
            .retain(|entry| entry.path == relative || !entry.path.starts_with(&relative));
        self.entries.extend(children);
        if let Some(explorer) = self.interface.explorer_mut() {
            explorer.set_entries(self.entries.iter().cloned());
        }
        true
    }

    /// Carrega documentos em `Loading` e avisa as falhas e as retenções.
    fn load_pending(&mut self) {
        let opened = match startup::load_pending(&mut self.app.state, &mut self.store, &self.access)
        {
            Ok(opened) => opened,
            Err(error) => {
                self.message = Some(error.to_string());
                return;
            }
        };
        for outcome in opened {
            match outcome {
                Opened::Loaded(id, bytes) => {
                    self.texts.loaded(id, &bytes);
                }
                Opened::Failed(id) => {
                    let name = self.name(id);
                    self.interface
                        .notify(Level::Error, format!("Não foi possível abrir {name}."));
                }
                Opened::Held(id, _) => {
                    let name = self.name(id);
                    self.interface.notify(
                        Level::Warning,
                        format!("{name} precisa de confirmação para abrir (arquivo grande ou fora do projeto)."),
                    );
                }
            }
        }
    }

    fn name(&self, id: DocumentId) -> String {
        self.app
            .state
            .document(id)
            .map_or_else(|| id.to_string(), |document| document.display_name())
    }

    fn check_external(&mut self, now: bool) -> bool {
        let changes = if now {
            self.checks
                .check(&mut self.app.state, &mut self.store, Instant::now())
        } else {
            self.checks
                .tick(&mut self.app.state, &mut self.store, Instant::now())
        };
        let changes = changes.unwrap_or_default();
        for (id, change) in &changes {
            if change.is_some() {
                let name = self.name(*id);
                self.interface.notify(
                    Level::Warning,
                    format!("{name} foi alterado fora do editor."),
                );
            }
        }
        !changes.is_empty()
    }

    fn persist(&self) {
        let (Some(dirs), Some(snapshot)) = (&self.dirs, &self.closing) else {
            return;
        };
        let result = save_session(&dirs.session_file(), snapshot)
            .and_then(|()| save_recent(&dirs.recent_file(), self.app.state.recent()));
        if let Err(error) = result {
            tracing::warn!(event = "session.save-failed", kind = ?error.kind(), "falha ao gravar a sessão");
        }
    }
}

impl CoreApplication for Viewer {
    type Event = Event<()>;

    fn info(&self) -> AppInfo {
        AppInfo {
            id: IDENTITY.directory,
            name: IDENTITY.name,
            version: IDENTITY.version,
        }
    }

    fn update(&mut self, event: Self::Event) -> Update {
        let update = match event {
            Event::Input(input) => self.handle(input),
            Event::Tick => {
                let expired = self.expire_notice();
                if self.check_external(false) | expired {
                    Update::Draw
                } else {
                    Update::Idle
                }
            }
            Event::Message(()) => Update::Idle,
        };
        if self.app.state.lifecycle() == Lifecycle::Closed {
            return Update::Exit;
        }
        self.interface.observe(&self.app.state);
        update
    }
}

impl View<()> for Viewer {
    fn draw(&self, frame: &mut ratatui::Frame<'_>) {
        render::draw(self, frame);
    }

    fn shutdown(&mut self) {
        self.persist();
    }
}

#[cfg(test)]
mod tests;
