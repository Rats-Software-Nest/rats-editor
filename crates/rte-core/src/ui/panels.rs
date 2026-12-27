//! Painéis lógicos: identificação, posição e visibilidade (G.01, G.02, G.04).

use crate::{
    app::EditorState,
    modes::{Capability, Flag, Mode, Region},
};

/// Área da janela onde um painel aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dock {
    /// Painel lateral esquerdo.
    Side,
    /// Painel de ferramentas à direita.
    Tool,
    /// Painel inferior.
    Bottom,
}

impl Dock {
    pub const ALL: [Self; 3] = [Self::Side, Self::Tool, Self::Bottom];

    /// Região de modo que precisa estar visível para a área aparecer.
    pub fn region(self) -> Region {
        match self {
            Self::Side => Region::SidePanel,
            Self::Tool => Region::ToolPanel,
            Self::Bottom => Region::BottomPanel,
        }
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

/// Painel lógico do editor (G.01). O editor central não é painel: ele está
/// sempre presente.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelId {
    Explorer,
    Search,
    SourceControl,
    Worktrees,
    Outline,
    Preview,
    Assistant,
    PullRequests,
    Terminal,
    Tasks,
    Diagnostics,
    Debugger,
}

/// Dados de registro de um painel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelInfo {
    /// Identificador estável para persistência, comandos e diagnóstico.
    pub id: &'static str,
    pub name: &'static str,
    /// Área padrão.
    pub dock: Dock,
    /// Capacidade de modo que o painel exige.
    pub capability: Capability,
}

impl PanelId {
    pub fn info(self) -> PanelInfo {
        use Capability as C;
        let (id, name, dock, capability) = match self {
            Self::Explorer => ("explorer", "Explorador", Dock::Side, C::FileExplorer),
            Self::Search => ("search", "Busca", Dock::Side, C::Search),
            Self::SourceControl => ("source-control", "Controle de versão", Dock::Side, C::Git),
            Self::Worktrees => ("worktrees", "Worktrees", Dock::Side, C::Worktrees),
            Self::Outline => ("outline", "Estrutura", Dock::Tool, C::Outline),
            Self::Preview => ("preview", "Prévia", Dock::Tool, C::MarkdownPreview),
            Self::Assistant => ("assistant", "Assistente", Dock::Tool, C::Assistant),
            Self::PullRequests => (
                "pull-requests",
                "Pull requests",
                Dock::Tool,
                C::PullRequests,
            ),
            Self::Terminal => ("terminal", "Terminal", Dock::Bottom, C::Terminal),
            Self::Tasks => ("tasks", "Tarefas", Dock::Bottom, C::Tasks),
            Self::Diagnostics => ("diagnostics", "Diagnósticos", Dock::Bottom, C::Diagnostics),
            Self::Debugger => ("debugger", "Depuração", Dock::Bottom, C::Debugger),
        };
        PanelInfo {
            id,
            name,
            dock,
            capability,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|panel| panel.info().id == id)
    }

    /// O modo oferece a ferramenta do painel.
    pub fn available_in(self, mode: Mode) -> bool {
        mode.capabilities().contains(self.info().capability)
    }

    /// Painéis de uma área, na ordem de apresentação.
    pub fn in_dock(dock: Dock) -> impl Iterator<Item = Self> {
        Self::ALL
            .iter()
            .copied()
            .filter(move |panel| panel.info().dock == dock)
    }
}

impl Flag for PanelId {
    const ALL: &'static [Self] = &[
        Self::Explorer,
        Self::Search,
        Self::SourceControl,
        Self::Worktrees,
        Self::Outline,
        Self::Preview,
        Self::Assistant,
        Self::PullRequests,
        Self::Terminal,
        Self::Tasks,
        Self::Diagnostics,
        Self::Debugger,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Painel escolhido em cada área (G.04).
///
/// Cada área mostra um painel por vez. A escolha é lembrada mesmo quando o
/// modo corrente não oferece o painel; nesse caso a área mostra o primeiro
/// painel disponível.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PanelSelection {
    chosen: [Option<PanelId>; 3],
}

impl PanelSelection {
    pub(crate) fn choose(&mut self, panel: PanelId) {
        self.chosen[panel.info().dock.index()] = Some(panel);
    }

    /// Painel que a área mostra no modo, mesmo que a região esteja oculta.
    pub fn selected(&self, dock: Dock, mode: Mode) -> Option<PanelId> {
        self.chosen[dock.index()]
            .filter(|panel| panel.available_in(mode))
            .or_else(|| PanelId::in_dock(dock).find(|panel| panel.available_in(mode)))
    }

    /// Painel visível na área no estado atual (G.02): região visível no modo
    /// corrente e painel disponível.
    pub fn visible(&self, dock: Dock, state: &EditorState) -> Option<PanelId> {
        state
            .modes()
            .is_visible(dock.region())
            .then(|| self.selected(dock, state.mode()))
            .flatten()
    }

    pub fn is_visible(&self, panel: PanelId, state: &EditorState) -> bool {
        self.visible(panel.info().dock, state) == Some(panel)
    }
}
