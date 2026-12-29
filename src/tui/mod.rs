//! Frontend de terminal (Frente K).
//!
//! [`Viewer`] implementa a `View` do `rats-runtime` e é conduzida pelo laço do
//! `rats-terminal`, que abre a tela alternativa e a restaura ao sair, inclusive
//! em pânico. O editor mostra, edita e salva documentos com abas, explorador,
//! números de linha, realce, paleta, barra de status, avisos e diálogos.

mod completion;
mod diagnostics;
mod dialog;
mod find;
pub mod keys;
mod mouse;
mod navigation;
mod rename;
mod render;
mod search;
mod symbols;
pub mod text;

use crate::{
    documents::Texts,
    highlight::Highlighter,
    lsp::{self, Lsp, ProcessLauncher},
    platform::{
        Directories, FsStore,
        external::ExternalChecks,
        session_file::{save_recent, save_session},
        startup::{self, Opened},
        workspace::{ListLimits, list_children, search_files},
    },
};
use keys::{Action, Edit, Motion};
use rats_core::{AppInfo, Application as CoreApplication, Update};
use rats_input::{Event as Input, Key, KeyState, Mouse};
use rats_runtime::{Event, Runtime, View};
use rats_theme::Theme;
use rats_widgets::ColorDepth;
use rte_core::{
    app::{
        Application, ConfirmationToken, Decision, DocumentId, ExternalResolution, IDENTITY,
        Lifecycle, LoadState, Request, SaveFailure, SaveOutcome, SessionSnapshot, StateError,
    },
    commands::{CommandId, CommandRegistry, Invocation, Outcome, ids},
    security::AccessPolicy,
    ui::{
        Explorer, Focus, Interface, Level, NotificationId, PaletteAction, PaletteItem, PanelId,
        ProjectFiles,
    },
};
use rte_text::{Position, Selection};
use std::{
    cell::Cell,
    collections::HashMap,
    io::{self, IsTerminal},
    num::NonZeroUsize,
    path::PathBuf,
    time::{Duration, Instant},
};

/// Idade máxima da listagem de arquivos do workspace usada pela paleta.
const PROJECT_REFRESH: Duration = Duration::from_secs(30);

/// Prazo do realce de sintaxe em cada desenho e em cada tique (K.05).
pub(crate) const HIGHLIGHT_DRAW_BUDGET: Duration = Duration::from_millis(15);
const HIGHLIGHT_TICK_BUDGET: Duration = Duration::from_millis(150);

/// Itens visíveis da paleta de uma vez.
pub(crate) const PALETTE_ROWS: usize = 12;

/// Tempo que um aviso que não é erro fica na linha de avisos.
const NOTICE_DURATION: Duration = Duration::from_secs(5);

/// O terminal pode receber a interface: entrada e saída interativas.
pub fn available() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// Conduz o visualizador até o usuário sair.
pub fn run(viewer: Viewer) -> io::Result<()> {
    let capacity = NonZeroUsize::new(16).expect("capacidade positiva");
    let waker = viewer.lsp.waker();
    let (runtime, sender) = Runtime::new(viewer, Duration::from_millis(500), capacity);
    waker.set(sender);
    rats_terminal::run(runtime)
}

/// Quem recebe o título da janela (`Viewer::on_title`).
type TitleSink = Box<dyn Fn(&str)>;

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
    /// Barra de busca no arquivo (L.1) e a última busca, para F3.
    pub(crate) find: Option<find::FindBar>,
    last_search: find::LastSearch,
    /// Painel de busca no projeto (L.3).
    pub(crate) project_search: search::ProjectSearch,
    /// A linha de substituição não coube no último desenho.
    pub(crate) find_replace_hidden: Cell<bool>,
    /// Diálogo aberto por cima do texto (K.07).
    pub(crate) dialog: Option<dialog::DialogState>,
    /// Geometria clicável do último desenho (K.10).
    pub(crate) hits: std::cell::RefCell<mouse::Hits>,
    /// Documento e âncora da seleção enquanto o botão esquerdo está apertado.
    dragging: Option<(DocumentId, usize)>,
    /// Último texto copiado no editor (K.11).
    pub(crate) clipboard: Option<String>,
    /// Cópia pedida ao host (OSC 52 no terminal), entregue pela `View`.
    clipboard_request: Option<rats_runtime::Clipboard>,
    /// Frontend de janela (Frente M).
    window: bool,
    /// Letra da última tecla com Alt na janela, cujo texto é descartado.
    alt_letter: Option<char>,
    /// Destino do título da janela e o último título entregue.
    title_sink: Option<TitleSink>,
    last_title: Option<String>,
    /// Servidores de linguagem e diagnósticos (Frente N).
    pub lsp: Lsp,
    /// Documentação aberta perto do cursor (N.2).
    pub(crate) hover: Option<navigation::HoverBox>,
    /// Pontos de antes de cada ida à definição, para Alt+B.
    jumps: Vec<navigation::Jump>,
    /// Lista de sugestões aberta (N.3).
    pub(crate) completion: Option<completion::CompletionMenu>,
    /// Último pedido de sugestões, e se foi feito à mão: só a resposta dele
    /// abre a lista.
    completion_wanted: Option<(u64, bool)>,
    /// Pedido de renomear em andamento, com a revisão de cada documento
    /// aberto quando ele saiu (N.4).
    rename_wanted: Option<(u64, HashMap<DocumentId, u64>)>,
    /// Símbolos para `@` e `#` na paleta (N.4).
    pub(crate) symbols: symbols::SymbolList,
    /// Realce de sintaxe por documento, com o caminho usado para escolher a
    /// gramática (K.05).
    pub(crate) highlights: std::cell::RefCell<HashMap<DocumentId, (Option<PathBuf>, Highlighter)>>,
    /// Arquivos do workspace (relativos à raiz) para a paleta, e quando foram
    /// listados: a listagem é refeita só depois de [`PROJECT_REFRESH`].
    project_files: Vec<PathBuf>,
    project_listed: Option<Instant>,
    /// Resultados da última consulta da paleta, para não refazer a busca a
    /// cada desenho e tecla.
    palette_cache: std::cell::RefCell<Option<(String, std::rc::Rc<Vec<PaletteItem>>)>>,
    /// Ignora a repetição da tecla que fechou a pergunta, para Enter segurado
    /// não virar novas linhas no documento.
    swallow_repeat: bool,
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
            dialog: None,
            hits: Default::default(),
            dragging: None,
            clipboard: None,
            clipboard_request: None,
            window: false,
            alt_letter: None,
            title_sink: None,
            last_title: None,
            lsp: Lsp::disabled(),
            hover: None,
            jumps: Vec::new(),
            completion: None,
            completion_wanted: None,
            rename_wanted: None,
            symbols: symbols::SymbolList::default(),
            find: None,
            last_search: Default::default(),
            project_search: Default::default(),
            find_replace_hidden: Cell::new(false),
            swallow_repeat: false,
            project_files: Vec::new(),
            highlights: std::cell::RefCell::new(HashMap::new()),
            project_listed: None,
            palette_cache: std::cell::RefCell::new(None),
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

    /// O editor roda numa janela (Frente M): Ctrl+V lê a área de
    /// transferência do sistema, e a letra de um atalho com Alt não vira
    /// texto.
    pub fn set_window(&mut self, window: bool) {
        self.window = window;
    }

    pub fn interface(&self) -> &Interface {
        &self.interface
    }

    fn handle(&mut self, input: Input) -> Update {
        // Texto, colagem e cliques também fecham a caixa do hover.
        if matches!(
            input,
            Input::Text(_) | Input::Paste(_) | Input::Mouse { .. }
        ) {
            self.hover = None;
        }
        // Colagem e cliques fecham a lista de sugestões.
        if matches!(input, Input::Paste(_) | Input::Mouse { .. }) {
            self.close_completion();
        }
        match input {
            Input::Key(chord, state @ (KeyState::Press | KeyState::Repeat)) => {
                // A janela manda o texto de Alt+letra (para o AltGr); a letra
                // de um atalho com Alt não deve ser digitada.
                self.alt_letter = match chord.key {
                    Key::Char(letter)
                        if self.window && chord.modifiers.alt && !chord.modifiers.control =>
                    {
                        Some(letter)
                    }
                    _ => None,
                };
                if state == KeyState::Press {
                    self.swallow_repeat = false;
                } else if self.swallow_repeat {
                    return Update::Idle;
                }
                // A caixa do hover some na próxima tecla; Esc só a fecha.
                if self.hover.take().is_some() && chord.key == Key::Escape {
                    return Update::Draw;
                }
                if self.dialog.is_some() {
                    // Tecla segurada não aciona botões nem confirma descartes;
                    // só repete digitação e apagar no campo do caminho.
                    if state == KeyState::Press || self.dialog_repeats(chord) {
                        self.dialog_key(chord);
                    }
                } else if self.interface.palette().is_some() {
                    self.palette_key(chord);
                } else if self.search_focused() && self.search_key(chord, state == KeyState::Repeat)
                {
                    // Tratada pelo painel de busca no projeto.
                } else if self.find_active() && self.find_key(chord, state == KeyState::Repeat) {
                    // Tratada pela barra de busca.
                } else if !self.panel_focused() && self.completion_key(chord) {
                    // Tratada pela lista de sugestões.
                } else if let Some(action) = keys::classic(chord)
                    && !(self.find_active() && keys::edits_text(&action))
                {
                    let complete = action == Action::Complete;
                    self.act(action, state == KeyState::Repeat);
                    if !complete {
                        self.completion_after_edit();
                    }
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
            Input::Mouse {
                action: action @ (Mouse::Press(_) | Mouse::Drag(_) | Mouse::Release(_)),
                column,
                row,
                modifiers,
            } => {
                self.mouse(action, column, row, modifiers);
                Update::Draw
            }
            Input::Paste(text) => {
                self.paste(text);
                Update::Draw
            }
            Input::Text(text) => {
                // Sem filtro de repetição: só Enter, Esc e cliques ligam
                // `swallow_repeat`, e eles não geram texto; texto de IME ou
                // de tecla morta pode chegar sem tecla antes.
                let alt_letter = self.alt_letter.take().is_some_and(|letter| {
                    let mut chars = text.chars();
                    chars
                        .next()
                        .is_some_and(|ch| ch.to_lowercase().eq(letter.to_lowercase()))
                        && chars.next().is_none()
                });
                if !alt_letter {
                    self.typed_text(&text);
                }
                Update::Draw
            }
            Input::Close => {
                // Fechar a janela vale como Ctrl+Q: pergunta sobre alterações
                // não salvas e grava a sessão.
                if self.dialog.is_none() {
                    self.command(Invocation::new(ids::QUIT));
                }
                Update::Draw
            }
            Input::ClipboardError(error) => {
                self.message = Some(if self.window {
                    format!(
                        "A área de transferência do sistema falhou ({}).",
                        text::sanitize(&error)
                    )
                } else {
                    format!(
                        "O terminal recusou a cópia ({}). O texto continua no editor para Ctrl+V.",
                        text::sanitize(&error)
                    )
                });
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

    fn act(&mut self, action: Action, repeat: bool) {
        self.message = None;
        // Tecla segurada repete só digitação, apagar e movimentos.
        if repeat
            && !matches!(
                action,
                Action::Edit(_) | Action::Move { .. } | Action::Enter
            )
        {
            return;
        }
        // Explorador sem espaço na tela não fica com o foco.
        if !self.explorer_fits() && self.panel_focused() {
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
            Action::Enter if self.explorer_focused() => self.explorer_enter(),
            Action::Enter => self.edit(Edit::Insert('\n')),
            Action::Edit(edit) => self.edit(edit),
            Action::Save => self.save(),
            Action::NewDocument => self.new_document(),
            Action::Reload => self.resolve_external(ExternalResolution::Reload),
            Action::KeepMine => self.resolve_external(ExternalResolution::KeepMine),
            Action::Palette(query) => self.open_palette(query),
            Action::Copy => {
                self.copy();
            }
            Action::Cut => self.cut(),
            // Na janela, colar lê a área de transferência do sistema; o
            // texto volta como `Input::Paste`.
            Action::Paste if self.window => {
                self.clipboard_request = Some(rats_runtime::Clipboard::Read);
            }
            Action::Paste => self.paste_internal(),
            Action::Find => self.open_find(),
            Action::ProjectSearch => self.open_project_search(),
            Action::Replace => self.open_replace(),
            Action::FindNext => self.find_step(rte_text::Direction::Forward),
            Action::NextDiagnostic => self.diagnostic_step(rte_text::Direction::Forward),
            Action::Hover => self.ask_server(lsp::Query::Hover),
            Action::Complete => self.request_completion(true),
            Action::Rename => self.open_rename(),
            Action::Definition => self.ask_server(lsp::Query::Definition),
            Action::Back => self.jump_back(),
            Action::PreviousDiagnostic => self.diagnostic_step(rte_text::Direction::Backward),
            Action::FindPrevious => self.find_step(rte_text::Direction::Backward),
        }
    }

    // --- Paleta (K.06) ---

    /// Abre a paleta e relista os arquivos do workspace para a busca.
    fn open_palette(&mut self, query: &str) {
        let stale = self
            .project_listed
            .is_none_or(|listed| listed.elapsed() >= PROJECT_REFRESH);
        if stale && let Some(root) = &self.root {
            self.project_files = search_files(root, ListLimits::default());
            self.project_listed = Some(Instant::now());
        }
        self.palette_cache.replace(None);
        self.interface.open_palette(query);
    }

    fn project(&self) -> Option<ProjectFiles<'_>> {
        self.root.as_deref().map(|root| ProjectFiles {
            root,
            files: &self.project_files,
        })
    }

    /// Resultados da paleta aberta.
    pub(crate) fn palette_results(&self) -> std::rc::Rc<Vec<PaletteItem>> {
        let Some(palette) = self.interface.palette() else {
            return Default::default();
        };
        if let Some((query, results)) = &*self.palette_cache.borrow()
            && query == palette.query()
        {
            return results.clone();
        }
        let results = std::rc::Rc::new(if palette.kind().is_external() {
            self.symbol_items(palette.query().get(1..).unwrap_or_default().trim())
        } else {
            palette.results_with(&self.app.state, &self.commands, self.project())
        });
        self.palette_cache
            .replace(Some((palette.query().to_owned(), results.clone())));
        results
    }

    /// Tecla com a paleta aberta.
    fn palette_key(&mut self, chord: rats_input::Chord) {
        use rats_input::Key;
        self.message = None;
        let count = self.palette_results().len();
        let Some(palette) = self.interface.palette_mut() else {
            return;
        };
        match chord.key {
            Key::Escape => {
                self.interface.close_palette();
                self.swallow_repeat = true;
            }
            Key::Up => palette.move_selection(-1, count),
            Key::Down => palette.move_selection(1, count),
            Key::PageUp | Key::PageDown if count > 0 => {
                // Paginar para nas pontas em vez de dar a volta.
                let current = palette.selected().min(count - 1);
                let target = if chord.key == Key::PageUp {
                    current.saturating_sub(PALETTE_ROWS)
                } else {
                    (current + PALETTE_ROWS).min(count - 1)
                };
                palette.move_selection(target as isize - current as isize, count);
            }
            Key::Backspace => {
                let mut query = palette.query().to_owned();
                query.pop();
                palette.set_query(query);
            }
            Key::Enter => {
                self.swallow_repeat = true;
                let action = self.interface.palette().and_then(|palette| {
                    let results = self.palette_results();
                    let index = palette.selected().min(results.len().checked_sub(1)?);
                    results.get(index).map(|item| item.action.clone())
                });
                if let Some(action) = action {
                    self.accept_palette(action);
                }
            }
            // Texto digitado chega depois, como `Event::Text`.
            _ => {}
        }
    }

    /// Texto digitado (`Event::Text`, com a caixa original): vai para o campo
    /// do diálogo, a consulta da paleta ou o documento ativo. Com o
    /// explorador em foco, não faz nada.
    fn typed_text(&mut self, text: &str) {
        self.message = None;
        if self.dialog.is_some() {
            return self.dialog_text(text);
        }
        let printable: String = text.chars().filter(|ch| !ch.is_control()).collect();
        if let Some(palette) = self.interface.palette_mut() {
            let query = format!("{}{printable}", palette.query());
            palette.set_query(query);
            return;
        }
        // Explorador sem espaço na tela não fica com o foco (como em `act`).
        if !self.explorer_fits() && self.panel_focused() {
            self.interface.focus_editor();
        }
        if self.search_focused() {
            return self.search_text(text);
        }
        if self.find_active() {
            return self.find_text(text);
        }
        if printable.is_empty() || self.explorer_focused() {
            return;
        }
        let Some(id) = self.app.state.active() else {
            return;
        };
        let result = self
            .texts
            .edit(&mut self.app.state, id, |editor| editor.insert(&printable));
        if let Err(error) = result {
            self.message = Some(self.describe(&error));
        }
        self.follow_cursor(id);
        if self.completion.is_some() {
            self.completion_after_edit();
        }
        if self.completion.is_none() {
            self.completion_trigger(&printable);
        }
    }

    /// Escolhe e executa o resultado `index` da paleta (clique, K.10).
    pub(super) fn pick_palette(&mut self, index: usize) {
        let results = self.palette_results();
        let Some(item) = results.get(index) else {
            return;
        };
        let action = item.action.clone();
        if let Some(palette) = self.interface.palette_mut() {
            let current = palette.selected().min(results.len() - 1);
            palette.move_selection(index as isize - current as isize, results.len());
        }
        self.swallow_repeat = true;
        self.accept_palette(action);
    }

    /// Executa o item escolhido na paleta.
    fn accept_palette(&mut self, action: PaletteAction) {
        if let PaletteAction::SwitchKind(kind) = action {
            let prefix = kind.prefix().map(String::from).unwrap_or_default();
            if let Some(palette) = self.interface.palette_mut() {
                palette.set_query(prefix);
            }
            return;
        }
        self.interface.close_palette();
        match action {
            PaletteAction::Command(id) => self.palette_command(id),
            PaletteAction::Document(id) => match self.app.state.activate(id) {
                Ok(()) => {
                    self.interface.focus_editor();
                    self.follow_cursor(id);
                }
                Err(error) => self.message = Some(self.describe(&error)),
            },
            PaletteAction::Open(path) => {
                self.open_file(path);
            }
            PaletteAction::GoToLine { line, column } => self.go_to(line, column),
            PaletteAction::Symbol(index) => self.go_to_symbol(index),
            PaletteAction::SwitchKind(_) => {}
        }
    }

    /// Comandos da paleta. Os que mexem no texto passam pelos mesmos caminhos
    /// dos atalhos; os que pedem argumentos ainda não têm onde recebê-los.
    fn palette_command(&mut self, id: CommandId) {
        let Some(spec) = self.commands.get(id) else {
            return;
        };
        if spec.arguments.iter().any(|argument| argument.required) {
            self.message = Some(format!(
                "\"{}\" precisa de argumentos, que a paleta ainda não pede.",
                spec.name
            ));
            return;
        }
        let invocation = Invocation::new(id);
        match id {
            ids::NEW_DOCUMENT => self.new_document(),
            ids::RELOAD_EXTERNAL => self.resolve_external(ExternalResolution::Reload),
            ids::KEEP_LOCAL => self.resolve_external(ExternalResolution::KeepMine),
            _ => self.command(invocation),
        }
    }

    /// Abre um arquivo (do explorador ou da paleta) e leva o foco ao texto.
    /// Abre (ou ativa) o arquivo; devolve o documento, ou `None` com o erro
    /// na linha de avisos.
    fn open_file(&mut self, path: PathBuf) -> Option<DocumentId> {
        match self.app.state.open_path(path) {
            Ok(id) => {
                self.load_pending();
                self.interface.focus_editor();
                self.follow_cursor(id);
                Some(id)
            }
            Err(error) => {
                self.message = Some(self.describe(&error));
                None
            }
        }
    }

    /// Leva o cursor à linha e coluna (contadas a partir de 1).
    fn go_to(&mut self, line: u32, column: Option<u32>) {
        let Some(id) = self.app.state.active() else {
            return;
        };
        let position = Position::new(
            line.saturating_sub(1) as usize,
            column.map_or(0, |column| column.saturating_sub(1) as usize),
        );
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            let byte = editor.buffer().byte_of(position);
            editor.set_selection(Selection::cursor(byte));
        });
        self.interface.focus_editor();
        self.follow_cursor(id);
    }

    /// Um painel (explorador ou busca) tem o foco.
    fn panel_focused(&self) -> bool {
        matches!(self.interface.focus(&self.app.state), Focus::Panel(_))
    }

    fn explorer_focused(&self) -> bool {
        matches!(
            self.interface.focus(&self.app.state),
            Focus::Panel(PanelId::Explorer)
        )
    }

    /// Aplica uma edição ao documento ativo e mantém o cursor visível.
    fn edit(&mut self, edit: Edit) {
        if self.panel_focused() {
            return;
        }
        let Some(id) = self.app.state.active() else {
            return;
        };
        let result = self
            .texts
            .edit(&mut self.app.state, id, |editor| match edit {
                Edit::Insert('\n') => editor.newline(),
                Edit::Insert(ch) => editor.insert(ch.encode_utf8(&mut [0; 4])),
                Edit::Backspace => editor.delete_backward(),
                Edit::Delete => editor.delete_forward(),
                Edit::Indent => {
                    if editor.selection().is_empty() {
                        let unit = editor.options().indent_unit();
                        editor.insert(&unit);
                    } else {
                        editor.indent();
                    }
                }
                Edit::Outdent => editor.outdent(),
                Edit::Undo => {
                    editor.undo();
                }
                Edit::Redo => {
                    editor.redo();
                }
                Edit::SelectAll => editor.select_all(),
                Edit::DuplicateLines => editor.duplicate_lines(),
                Edit::MoveLinesUp => editor.move_lines_up(),
                Edit::MoveLinesDown => editor.move_lines_down(),
            });
        if let Err(error) = result {
            self.message = Some(self.describe(&error));
        }
        self.follow_cursor(id);
    }

    /// Salva o documento ativo; sem caminho, pergunta onde.
    fn save(&mut self) {
        let Some(id) = self.app.state.active() else {
            return;
        };
        if self
            .app
            .state
            .document(id)
            .is_some_and(|document| document.path().is_none())
        {
            self.open_save_as(id, String::new());
            return;
        }
        let result = self.texts.save(&mut self.app.state, &mut self.store, id);
        self.report_save(id, result);
    }

    fn report_save(&mut self, id: DocumentId, result: Result<SaveOutcome, StateError>) {
        let name = self.name(id);
        self.message = Some(match result {
            Ok(SaveOutcome::Saved(_)) => format!("{name} salvo."),
            Ok(SaveOutcome::Conflict(_)) => {
                self.message = None;
                return self.open_conflict(id);
            }
            Ok(SaveOutcome::Failed(failure)) => format!(
                "Não foi possível gravar {name}: {}.",
                match failure {
                    SaveFailure::PermissionDenied => "sem permissão",
                    SaveFailure::NotFound => "a pasta não existe",
                    SaveFailure::Other => "erro do sistema de arquivos",
                }
            ),
            Err(error) => self.describe(&error),
        });
    }

    fn new_document(&mut self) {
        match self.texts.open_untitled(&mut self.app.state) {
            Ok(id) => {
                self.interface.focus_editor();
                self.follow_cursor(id);
            }
            Err(error) => self.message = Some(self.describe(&error)),
        }
    }

    /// Recarrega o arquivo ou mantém a versão do editor depois de uma mudança
    /// externa. Recarregar com alterações pede confirmação.
    fn resolve_external(&mut self, resolution: ExternalResolution) {
        let Some(id) = self.app.state.active() else {
            return;
        };
        let name = self.name(id);
        match self
            .texts
            .resolve_external(&mut self.app.state, id, resolution)
        {
            Ok(Request::NeedsConfirmation(confirmation)) => {
                self.open_confirm(confirmation.token, Action::Reload);
            }
            Ok(_) if resolution == ExternalResolution::Reload => {
                self.load_pending();
                // Falhas e retenções já viraram aviso em `load_pending`.
                let ready = self
                    .app
                    .state
                    .document(id)
                    .is_some_and(|document| document.is_ready());
                if self.message.is_none() && ready {
                    self.message = Some(format!("{name} recarregado."));
                }
            }
            Ok(_) => {
                self.message = Some(format!(
                    "Mantida a sua versão de {name}. Ctrl+S grava por cima do arquivo."
                ));
            }
            Err(error) => self.message = Some(self.describe(&error)),
        }
        self.follow_cursor(id);
    }

    /// Confirma um descarte pedido e completa o que ele liberou: saída,
    /// fechamento ou recarregamento.
    fn confirm_discard(&mut self, token: ConfirmationToken) {
        let snapshot = self.app.state.snapshot();
        match self.app.state.confirm(token, Decision::Discard) {
            Ok(_) => self.after_closed(snapshot),
            Err(error) => self.message = Some(self.describe(&error)),
        }
        self.texts.retain_ready(&self.app.state);
        self.load_pending();
    }

    /// Erro do estado em palavras, com o nome do documento.
    fn describe(&self, error: &StateError) -> String {
        match error {
            StateError::ReadOnly(id) => format!("{} é somente leitura.", self.name(*id)),
            StateError::AlreadyOpen(id) => {
                format!("Esse caminho já está aberto em {}.", self.name(*id))
            }
            StateError::NoExternalChange(id) => {
                format!("{} não mudou fora do editor.", self.name(*id))
            }
            other => other.to_string(),
        }
    }

    /// O explorador cabe na largura desenhada por último.
    fn explorer_fits(&self) -> bool {
        render::explorer_fits(self.body_width.get())
    }

    /// Avança o realce do documento ativo quando o desenho não alcançou a
    /// tela no prazo. Devolve `true` se for preciso desenhar de novo.
    fn catch_up_highlight(&mut self) -> bool {
        let Some(id) = self.app.state.active() else {
            return false;
        };
        let Some(text) = self.texts.get(id) else {
            return false;
        };
        let mut highlights = self.highlights.borrow_mut();
        match highlights.get_mut(&id) {
            Some((_, highlighter)) if highlighter.pending() => {
                highlighter.catch_up(text.editor.buffer(), HIGHLIGHT_TICK_BUDGET)
            }
            _ => false,
        }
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
        let snapshot = (invocation.id == ids::QUIT).then(|| self.app.state.snapshot());
        match self
            .commands
            .execute(&mut self.app.state, invocation.clone())
        {
            Ok(executed) => match executed.outcome {
                Outcome::NeedsConfirmation(confirmation) => {
                    self.open_confirm(confirmation.token, Action::Command(invocation));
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
        self.open_file(path);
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
                    // Texto novo (abertura ou recarregamento): a análise
                    // guardada não vale mais.
                    self.highlights.borrow_mut().remove(&id);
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

    /// Título da janela: documento ativo (com "● " se modificado), pasta do
    /// projeto e o nome do programa.
    pub fn title(&self) -> String {
        let mut parts = Vec::new();
        if let Some(document) = self.app.state.active_document() {
            let marker = if document.is_modified() { "● " } else { "" };
            parts.push(format!("{marker}{}", document.display_name()));
        }
        if let Some(project) = self
            .root
            .as_deref()
            .and_then(|root| root.file_name())
            .map(|name| name.to_string_lossy().into_owned())
        {
            parts.push(project);
        }
        parts.push("rte".to_owned());
        text::sanitize(&parts.join(" — ")).into_owned()
    }

    /// Liga os servidores de linguagem da tabela (embutidos e `[lsp]`),
    /// iniciados com autorização a cada execução
    /// (`security.external-processes`).
    pub fn enable_lsp(&mut self, servers: lsp::servers::ServerTable) {
        let permission = self.app.settings.security.external_processes;
        self.lsp.set_servers(servers);
        self.lsp.enable(Box::new(ProcessLauncher), permission);
    }

    /// Sincroniza documentos e diagnósticos com os servidores; devolve se a
    /// tela precisa ser redesenhada.
    fn sync_lsp(&mut self) -> bool {
        let state = &self.app.state;
        let documents = state
            .documents()
            .iter()
            .filter(|document| document.is_ready())
            .filter_map(|document| {
                let path = document.path()?;
                let content = self.texts.get(document.id())?;
                Some(lsp::OpenDocument {
                    id: document.id(),
                    path,
                    revision: content.editor.buffer().revision(),
                    stamp: document.stamp(),
                    buffer: content.editor.buffer(),
                })
            })
            .collect();
        let context = lsp::Context {
            root: self.root.as_deref(),
            may_start: state
                .mode()
                .capabilities()
                .contains(rte_core::modes::Capability::Diagnostics),
            may_ask: self.dialog.is_none(),
            documents,
        };
        let sync = self.lsp.sync(context);
        for notice in &sync.notices {
            self.interface.notify(Level::Info, notice.clone());
        }
        let asked = sync.ask.is_some();
        if let Some(request) = sync.ask {
            self.open_start_server(request);
        }
        let answered = !sync.answers.is_empty();
        self.answered(sync.answers);
        sync.changed || asked || answered || !sync.notices.is_empty()
    }

    /// Recebe o título sempre que ele muda (a janela o mostra; o terminal não
    /// usa).
    pub fn on_title(&mut self, sink: impl Fn(&str) + 'static) {
        self.title_sink = Some(Box::new(sink));
        self.last_title = None;
        self.publish_title();
    }

    fn publish_title(&mut self) {
        let Some(sink) = &self.title_sink else {
            return;
        };
        let title = self.title();
        if self.last_title.as_deref() != Some(title.as_str()) {
            sink(&title);
            self.last_title = Some(title);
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
        // Resultados da busca no projeto que chegaram desde o último evento.
        let searched = self.project_search.poll();
        let update = match event {
            Event::Input(input) => self.handle(input),
            Event::Tick => {
                let expired =
                    self.expire_notice() | self.catch_up_highlight() | self.catch_up_find();
                if self.check_external(false) | expired | searched {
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
        self.sync_palette_symbols();
        let diagnostics = self.sync_lsp();
        self.interface.observe(&self.app.state);
        self.publish_title();
        if diagnostics && update == Update::Idle {
            Update::Draw
        } else {
            update
        }
    }
}

impl View<()> for Viewer {
    fn draw(&self, frame: &mut ratatui::Frame<'_>) {
        render::draw(self, frame);
    }

    fn take_clipboard_request(&mut self) -> Option<rats_runtime::Clipboard> {
        self.clipboard_request.take()
    }

    /// A janela só fecha pelo fluxo do Ctrl+Q (ver `Input::Close`).
    fn allow_window_close(&self) -> bool {
        false
    }

    fn shutdown(&mut self) {
        self.persist();
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_completion;
#[cfg(test)]
mod tests_edit;
#[cfg(test)]
mod tests_find;
#[cfg(test)]
mod tests_highlight;
#[cfg(test)]
mod tests_lsp;
#[cfg(test)]
mod tests_mouse;
#[cfg(test)]
mod tests_navigation;
#[cfg(test)]
mod tests_palette;
#[cfg(test)]
mod tests_search;
#[cfg(test)]
mod tests_symbols;
#[cfg(test)]
mod tests_window;
