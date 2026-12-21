//! Catálogo e execução dos comandos nativos (D.08, D.09 e D.10).

use super::{
    Argument, ArgumentKind, ArgumentSpec, Category, CommandError, CommandId, CommandSpec, Executed,
    HistoryEntry, Invocation, Outcome, Unavailable,
};
use crate::{
    app::{Decision, DocumentId, EditorState, ExternalResolution, LoadState, Request},
    error::StateError,
    modes::{Mode, Region},
};

/// IDs dos comandos nativos.
pub mod ids {
    use super::CommandId;

    pub const QUIT: CommandId = CommandId::new("app.quit");
    pub const NEW_DOCUMENT: CommandId = CommandId::new("document.new");
    pub const OPEN_DOCUMENT: CommandId = CommandId::new("document.open");
    pub const CLOSE_DOCUMENT: CommandId = CommandId::new("document.close");
    pub const RETRY_LOADING: CommandId = CommandId::new("document.retry");
    pub const CLOSE_OTHERS: CommandId = CommandId::new("document.close-others");
    pub const CLOSE_ALL: CommandId = CommandId::new("document.close-all");
    pub const PIN_DOCUMENT: CommandId = CommandId::new("document.pin");
    pub const UNPIN_DOCUMENT: CommandId = CommandId::new("document.unpin");
    pub const RELOAD_EXTERNAL: CommandId = CommandId::new("document.reload");
    pub const KEEP_LOCAL: CommandId = CommandId::new("document.keep-local");
    pub const NEXT_DOCUMENT: CommandId = CommandId::new("navigation.next");
    pub const PREVIOUS_DOCUMENT: CommandId = CommandId::new("navigation.previous");
    pub const ACTIVATE_DOCUMENT: CommandId = CommandId::new("navigation.activate");
    pub const SWITCH_MODE: CommandId = CommandId::new("mode.switch");
    pub const MODE_MINIMAL: CommandId = CommandId::new("mode.minimal");
    pub const MODE_FOCUS: CommandId = CommandId::new("mode.focus");
    pub const MODE_DEV: CommandId = CommandId::new("mode.dev");
    pub const MODE_WRITE: CommandId = CommandId::new("mode.write");
    pub const MODE_REVIEW: CommandId = CommandId::new("mode.review");
    pub const MODE_WORKTREE: CommandId = CommandId::new("mode.worktree");
    pub const MODE_DEBUG: CommandId = CommandId::new("mode.debug");
    pub const MODE_ASSIST: CommandId = CommandId::new("mode.assist");
    pub const SHOW_REGION: CommandId = CommandId::new("layout.show-region");
    pub const HIDE_REGION: CommandId = CommandId::new("layout.hide-region");
    pub const TOGGLE_REGION: CommandId = CommandId::new("layout.toggle-region");
    pub const RESET_LAYOUT: CommandId = CommandId::new("layout.reset");
    pub const DISCARD: CommandId = CommandId::new("dialog.discard");
    pub const CANCEL: CommandId = CommandId::new("dialog.cancel");

    /// Comando de atalho que ativa um modo.
    pub fn mode(mode: crate::modes::Mode) -> CommandId {
        use crate::modes::Mode::*;
        match mode {
            Minimal => MODE_MINIMAL,
            Focus => MODE_FOCUS,
            Development => MODE_DEV,
            Writing => MODE_WRITE,
            Review => MODE_REVIEW,
            Worktree => MODE_WORKTREE,
            Debug => MODE_DEBUG,
            Assisted => MODE_ASSIST,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Quit,
    NewDocument,
    OpenDocument,
    CloseDocument,
    CloseOthers,
    CloseAll,
    Pin(bool),
    External(ExternalResolution),
    RetryLoading,
    Step(Direction),
    Activate,
    SwitchMode,
    SwitchTo(Mode),
    SetRegion(Option<bool>),
    ResetLayout,
    Resolve(Decision),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Direction {
    Next,
    Previous,
}

#[derive(Debug, Clone)]
pub(super) struct Command {
    pub(super) spec: CommandSpec,
    action: Action,
}

const DOCUMENT_OPTIONAL: &[ArgumentSpec] = &[ArgumentSpec {
    name: "documento",
    kind: ArgumentKind::Document,
    required: false,
    description: "Documento alvo; o ativo quando omitido",
}];
const DOCUMENT_REQUIRED: &[ArgumentSpec] = &[ArgumentSpec {
    name: "documento",
    kind: ArgumentKind::Document,
    required: true,
    description: "Documento a ativar",
}];
const PATH_REQUIRED: &[ArgumentSpec] = &[ArgumentSpec {
    name: "caminho",
    kind: ArgumentKind::Path,
    required: true,
    description: "Caminho do arquivo, no formato nativo",
}];
const MODE_REQUIRED: &[ArgumentSpec] = &[ArgumentSpec {
    name: "modo",
    kind: ArgumentKind::Mode,
    required: true,
    description: "Modo de interface de destino",
}];
const REGION_REQUIRED: &[ArgumentSpec] = &[
    ArgumentSpec {
        name: "região",
        kind: ArgumentKind::Region,
        required: true,
        description: "Região lógica da interface",
    },
    ArgumentSpec {
        name: "modo",
        kind: ArgumentKind::Mode,
        required: false,
        description: "Modo cujo layout será ajustado; o corrente quando omitido",
    },
];

#[allow(clippy::too_many_arguments)]
fn command(
    id: CommandId,
    name: &'static str,
    description: &'static str,
    category: Category,
    keywords: &'static [&'static str],
    arguments: &'static [ArgumentSpec],
    flags: (bool, bool),
    action: Action,
) -> Command {
    let (may_confirm, reversible) = flags;
    Command {
        spec: CommandSpec {
            id,
            name,
            description,
            category,
            keywords,
            arguments,
            may_confirm,
            reversible,
        },
        action,
    }
}

/// Catálogo nativo, na ordem de apresentação.
pub(super) fn catalog() -> Vec<Command> {
    use Category::{Application, Dialog, Document, Layout, Navigation};
    const PLAIN: (bool, bool) = (false, false);
    const CONFIRMS: (bool, bool) = (true, false);
    const REVERSIBLE: (bool, bool) = (false, true);

    let mut commands = vec![
        command(
            ids::NEW_DOCUMENT,
            "Novo documento",
            "Cria um documento sem nome e o torna ativo",
            Document,
            &["criar", "arquivo", "vazio"],
            &[],
            PLAIN,
            Action::NewDocument,
        ),
        command(
            ids::OPEN_DOCUMENT,
            "Abrir documento",
            "Registra a abertura de um caminho e o torna ativo",
            Document,
            &["arquivo", "carregar"],
            PATH_REQUIRED,
            PLAIN,
            Action::OpenDocument,
        ),
        command(
            ids::CLOSE_DOCUMENT,
            "Fechar documento",
            "Fecha o documento, pedindo confirmação se houver alterações não salvas",
            Document,
            &["aba", "descartar"],
            DOCUMENT_OPTIONAL,
            CONFIRMS,
            Action::CloseDocument,
        ),
        command(
            ids::CLOSE_OTHERS,
            "Fechar os outros",
            "Fecha os demais documentos não fixados, pedindo confirmação se houver alterações",
            Document,
            &["abas", "limpar"],
            DOCUMENT_OPTIONAL,
            CONFIRMS,
            Action::CloseOthers,
        ),
        command(
            ids::CLOSE_ALL,
            "Fechar todos",
            "Fecha todos os documentos não fixados, pedindo confirmação se houver alterações",
            Document,
            &["abas", "limpar"],
            &[],
            CONFIRMS,
            Action::CloseAll,
        ),
        command(
            ids::PIN_DOCUMENT,
            "Fixar aba",
            "Mantém o documento no grupo de abas fixadas",
            Document,
            &["aba", "prender"],
            DOCUMENT_OPTIONAL,
            PLAIN,
            Action::Pin(true),
        ),
        command(
            ids::UNPIN_DOCUMENT,
            "Desafixar aba",
            "Devolve o documento ao grupo de abas não fixadas",
            Document,
            &["aba", "soltar"],
            DOCUMENT_OPTIONAL,
            PLAIN,
            Action::Pin(false),
        ),
        command(
            ids::RELOAD_EXTERNAL,
            "Recarregar do disco",
            "Lê de novo um arquivo alterado fora do editor, pedindo confirmação se houver alterações",
            Document,
            &["externo", "conflito", "recarregar"],
            DOCUMENT_OPTIONAL,
            CONFIRMS,
            Action::External(ExternalResolution::Reload),
        ),
        command(
            ids::KEEP_LOCAL,
            "Manter versão do editor",
            "Mantém o conteúdo do editor diante de uma alteração externa; o próximo salvamento substitui o arquivo",
            Document,
            &["externo", "conflito", "manter"],
            DOCUMENT_OPTIONAL,
            PLAIN,
            Action::External(ExternalResolution::KeepMine),
        ),
        command(
            ids::RETRY_LOADING,
            "Tentar carregar de novo",
            "Volta a carregar um documento cuja leitura falhou",
            Document,
            &["recarregar", "erro", "recuperar"],
            DOCUMENT_OPTIONAL,
            PLAIN,
            Action::RetryLoading,
        ),
        command(
            ids::NEXT_DOCUMENT,
            "Próximo documento",
            "Ativa o documento seguinte na ordem das abas, voltando ao primeiro no fim",
            Navigation,
            &["aba", "seguinte"],
            &[],
            REVERSIBLE,
            Action::Step(Direction::Next),
        ),
        command(
            ids::PREVIOUS_DOCUMENT,
            "Documento anterior",
            "Ativa o documento anterior na ordem das abas, indo ao último no início",
            Navigation,
            &["aba", "voltar"],
            &[],
            REVERSIBLE,
            Action::Step(Direction::Previous),
        ),
        command(
            ids::ACTIVATE_DOCUMENT,
            "Ir para documento",
            "Ativa um documento aberto",
            Navigation,
            &["aba", "buffer", "selecionar"],
            DOCUMENT_REQUIRED,
            REVERSIBLE,
            Action::Activate,
        ),
        command(
            ids::SWITCH_MODE,
            "Trocar modo",
            "Troca o modo de interface sem perder documentos",
            Category::Mode,
            &["interface", "experiência"],
            MODE_REQUIRED,
            REVERSIBLE,
            Action::SwitchMode,
        ),
    ];

    for mode in Mode::ALL {
        let (name, description) = match mode {
            Mode::Minimal => ("Modo minimalista", "Ativa o modo minimalista"),
            Mode::Focus => ("Modo foco", "Ativa o modo foco"),
            Mode::Development => ("Modo desenvolvimento", "Ativa o modo desenvolvimento"),
            Mode::Writing => ("Modo escrita", "Ativa o modo escrita"),
            Mode::Review => ("Modo revisão", "Ativa o modo revisão"),
            Mode::Worktree => ("Modo worktree", "Ativa o modo worktree"),
            Mode::Debug => ("Modo depuração", "Ativa o modo depuração"),
            Mode::Assisted => ("Modo assistido", "Ativa o modo assistido"),
        };
        commands.push(command(
            ids::mode(mode),
            name,
            description,
            Category::Mode,
            &["interface"],
            &[],
            REVERSIBLE,
            Action::SwitchTo(mode),
        ));
    }

    commands.extend([
        command(
            ids::SHOW_REGION,
            "Mostrar região",
            "Mostra uma região no modo corrente",
            Layout,
            &["painel", "exibir"],
            REGION_REQUIRED,
            REVERSIBLE,
            Action::SetRegion(Some(true)),
        ),
        command(
            ids::HIDE_REGION,
            "Ocultar região",
            "Oculta uma região no modo corrente; avisos críticos não podem ser ocultados",
            Layout,
            &["painel", "esconder"],
            REGION_REQUIRED,
            REVERSIBLE,
            Action::SetRegion(Some(false)),
        ),
        command(
            ids::TOGGLE_REGION,
            "Alternar região",
            "Mostra ou oculta uma região no modo corrente",
            Layout,
            &["painel"],
            REGION_REQUIRED,
            REVERSIBLE,
            Action::SetRegion(None),
        ),
        command(
            ids::RESET_LAYOUT,
            "Restaurar layout do modo",
            "Descarta os ajustes de visibilidade do modo corrente",
            Layout,
            &["padrão", "redefinir"],
            &[],
            PLAIN,
            Action::ResetLayout,
        ),
        command(
            ids::DISCARD,
            "Descartar e continuar",
            "Confirma a operação pendente, descartando as alterações não salvas",
            Dialog,
            &["confirmar", "sim"],
            &[],
            PLAIN,
            Action::Resolve(Decision::Discard),
        ),
        command(
            ids::CANCEL,
            "Cancelar",
            "Cancela a operação pendente sem mudanças",
            Dialog,
            &["não", "voltar"],
            &[],
            PLAIN,
            Action::Resolve(Decision::Cancel),
        ),
        command(
            ids::QUIT,
            "Sair",
            "Encerra o editor, pedindo confirmação se houver alterações não salvas",
            Application,
            &["encerrar", "fechar"],
            &[],
            CONFIRMS,
            Action::Quit,
        ),
    ]);
    commands
}

pub(super) fn availability(state: &EditorState, command: &Command) -> Result<(), Unavailable> {
    let documents = state.documents().len();
    match command.action {
        Action::CloseDocument
        | Action::CloseOthers
        | Action::CloseAll
        | Action::Pin(_)
        | Action::Activate
            if documents == 0 =>
        {
            Err(Unavailable::NoDocuments)
        }
        Action::External(_)
            if !state
                .documents()
                .iter()
                .any(|document| document.external_change().is_some()) =>
        {
            Err(Unavailable::NoExternalChange)
        }
        Action::Step(_) if documents == 0 => Err(Unavailable::NoDocuments),
        Action::Step(_) if documents == 1 => Err(Unavailable::SingleDocument),
        Action::RetryLoading
            if !state
                .documents()
                .iter()
                .any(|document| matches!(document.load_state(), LoadState::Failed(_))) =>
        {
            Err(Unavailable::NoFailedDocument)
        }
        Action::SwitchTo(mode) if state.mode() == mode => Err(Unavailable::AlreadyInMode),
        Action::Resolve(_) if state.pending_confirmation().is_none() => {
            Err(Unavailable::NoPendingConfirmation)
        }
        _ => Ok(()),
    }
}

pub(super) fn run(
    command: &Command,
    state: &mut EditorState,
    invocation: Invocation,
) -> Result<Executed, CommandError> {
    let id = invocation.id;
    let first = invocation.arguments.first().cloned();
    let second = invocation.arguments.get(1).cloned();
    let recorded = |inverse: Option<Invocation>| {
        Some(HistoryEntry {
            invocation: invocation.clone(),
            inverse,
        })
    };

    let (outcome, history) = match command.action {
        Action::Quit => {
            let outcome = request(state.request_quit()?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
        Action::NewDocument => {
            let document = state.open_untitled()?;
            (Outcome::Opened(document), recorded(None))
        }
        Action::OpenDocument => {
            let Some(Argument::Path(path)) = first else {
                unreachable!("argumento validado pelo registro");
            };
            if let Some(existing) = state.find_path(&path) {
                let previous = state.active();
                state.open_path(path)?;
                let history = match previous {
                    Some(previous) if previous != existing => recorded(Some(
                        Invocation::new(ids::ACTIVATE_DOCUMENT).with(Argument::Document(previous)),
                    )),
                    Some(_) => None,
                    None => recorded(None),
                };
                (Outcome::Activated(existing), history)
            } else {
                let document = state.open_path(path)?;
                (Outcome::Opened(document), recorded(None))
            }
        }
        Action::CloseOthers => {
            let document = target(state, first, id)?;
            let outcome = request(state.request_close_others(document)?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
        Action::CloseAll => {
            let outcome = request(state.request_close_all()?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
        Action::Pin(pinned) => {
            let document = target(state, first, id)?;
            let before = state.document(document).map(|d| d.is_pinned());
            if pinned {
                state.pin(document)?;
            } else {
                state.unpin(document)?;
            }
            let history = (before != Some(pinned)).then(|| recorded(None)).flatten();
            (Outcome::Done, history)
        }
        Action::External(resolution) => {
            let document = match first {
                Some(_) => target(state, first, id)?,
                None => external_target(state, id)?,
            };
            let outcome = request(state.resolve_external(document, resolution)?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
        Action::CloseDocument => {
            let document = target(state, first, id)?;
            let outcome = request(state.request_close(document)?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
        Action::RetryLoading => {
            let document = match first {
                Some(_) => target(state, first, id)?,
                None => failed_target(state, id)?,
            };
            state.retry_loading(document)?;
            (Outcome::Done, recorded(None))
        }
        Action::Step(direction) => {
            let document = neighbour(state, direction);
            activate(state, document, &recorded)?
        }
        Action::Activate => {
            let Some(Argument::Document(document)) = first else {
                unreachable!("argumento validado pelo registro");
            };
            activate(state, document, &recorded)?
        }
        Action::SwitchMode | Action::SwitchTo(_) => {
            let mode = match (command.action, first) {
                (Action::SwitchTo(mode), _) | (_, Some(Argument::Mode(mode))) => mode,
                _ => unreachable!("argumento validado pelo registro"),
            };
            let switch = state.switch_mode(mode)?;
            let inverse = Invocation::new(ids::SWITCH_MODE).with(Argument::Mode(switch.from));
            let history = switch.changed().then(|| recorded(Some(inverse))).flatten();
            (Outcome::ModeSwitched(switch), history)
        }
        Action::SetRegion(visible) => {
            let Some(Argument::Region(region)) = first else {
                unreachable!("argumento validado pelo registro");
            };
            let mode = match second {
                Some(Argument::Mode(mode)) => mode,
                _ => state.mode(),
            };
            let before = state.modes().visible_regions(mode).contains(region);
            let visible = visible.unwrap_or(!before);
            state.set_region_visible_in(mode, region, visible)?;
            let history = (before != visible)
                .then(|| recorded(Some(region_inverse(mode, region, before))))
                .flatten();
            (Outcome::Done, history)
        }
        Action::ResetLayout => {
            let mode = state.mode();
            let changed = state.modes().overrides().iter().any(|o| o.mode == mode);
            state.reset_layout()?;
            (Outcome::Done, changed.then(|| recorded(None)).flatten())
        }
        Action::Resolve(decision) => {
            let token = state
                .pending_confirmation()
                .map(|confirmation| confirmation.token)
                .ok_or(CommandError::Unavailable(
                    id,
                    Unavailable::NoPendingConfirmation,
                ))?;
            let outcome = request(state.confirm(token, decision)?);
            let history = (outcome == Outcome::Done).then(|| recorded(None)).flatten();
            (outcome, history)
        }
    };
    Ok(Executed { outcome, history })
}

fn request(request: Request) -> Outcome {
    match request {
        Request::Completed => Outcome::Done,
        Request::NeedsConfirmation(confirmation) => Outcome::NeedsConfirmation(confirmation),
        Request::Cancelled => Outcome::Cancelled,
    }
}

/// Documento indicado no argumento ou, na falta dele, o ativo.
fn target(
    state: &EditorState,
    argument: Option<Argument>,
    id: CommandId,
) -> Result<DocumentId, CommandError> {
    match argument {
        Some(Argument::Document(document)) => Ok(document),
        _ => state
            .active()
            .ok_or(CommandError::Unavailable(id, Unavailable::NoDocuments)),
    }
}

fn neighbour(state: &EditorState, direction: Direction) -> DocumentId {
    let documents = state.documents();
    let current = state
        .active()
        .and_then(|active| documents.iter().position(|d| d.id() == active));
    let index = match (direction, current) {
        (Direction::Next, Some(index)) => (index + 1) % documents.len(),
        (Direction::Previous, Some(index)) => (index + documents.len() - 1) % documents.len(),
        (Direction::Next, None) => 0,
        (Direction::Previous, None) => documents.len() - 1,
    };
    documents[index].id()
}

fn activate(
    state: &mut EditorState,
    document: DocumentId,
    recorded: &dyn Fn(Option<Invocation>) -> Option<HistoryEntry>,
) -> Result<(Outcome, Option<HistoryEntry>), StateError> {
    let previous = state.active();
    state.activate(document)?;
    let history = match previous {
        Some(previous) if previous != document => recorded(Some(
            Invocation::new(ids::ACTIVATE_DOCUMENT).with(Argument::Document(previous)),
        )),
        Some(_) => None,
        None => recorded(None),
    };
    Ok((Outcome::Activated(document), history))
}

/// Inverso de um ajuste de região, preso ao modo ajustado para continuar
/// correto mesmo que o modo corrente mude antes do desfazer.
fn region_inverse(mode: Mode, region: Region, was_visible: bool) -> Invocation {
    let id = if was_visible {
        ids::SHOW_REGION
    } else {
        ids::HIDE_REGION
    };
    Invocation::new(id)
        .with(Argument::Region(region))
        .with(Argument::Mode(mode))
}

/// Sem argumento, os comandos de mudança externa usam o ativo se ele tem uma
/// mudança pendente; senão, o primeiro documento com mudança na ordem das abas.
fn external_target(state: &EditorState, id: CommandId) -> Result<DocumentId, CommandError> {
    let changed = |document: &&crate::app::DocumentState| document.external_change().is_some();
    state
        .active_document()
        .filter(changed)
        .or_else(|| state.documents().iter().find(changed))
        .map(|document| document.id())
        .ok_or(CommandError::Unavailable(id, Unavailable::NoExternalChange))
}

/// Sem argumento, `document.retry` usa o ativo se ele falhou; senão, o primeiro
/// documento com falha na ordem das abas.
fn failed_target(state: &EditorState, id: CommandId) -> Result<DocumentId, CommandError> {
    let failed = |document: &&crate::app::DocumentState| {
        matches!(document.load_state(), LoadState::Failed(_))
    };
    state
        .active_document()
        .filter(failed)
        .or_else(|| state.documents().iter().find(failed))
        .map(|document| document.id())
        .ok_or(CommandError::Unavailable(id, Unavailable::NoFailedDocument))
}
