//! Registro dos oito modos de interface, capacidades e visibilidade (Frente C).
//!
//! O modo decide quais ferramentas estão disponíveis e quais regiões aparecem
//! por padrão. Ele é independente do frontend (TUI ou GUI) e do perfil de
//! edição: nenhum dado daqui depende de [`crate::frontend::Presentation`] ou de
//! [`crate::keymap::Keymap`].

mod capabilities;
mod flags;
mod layout;

pub use capabilities::{Capabilities, Capability};
pub use flags::{Flag, FlagSet};
pub use layout::{LayoutOverride, ModeState, Region, Regions};

/// Modo de interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Minimal,
    Focus,
    Development,
    Writing,
    Review,
    Worktree,
    Debug,
    Assisted,
}

/// Dados de registro de um modo (C.01 e C.02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeInfo {
    /// Identificador estável para persistência e configuração.
    pub id: &'static str,
    /// Nome apresentado ao usuário.
    pub name: &'static str,
    pub purpose: &'static str,
    pub long_flag: &'static str,
    pub short_flag: &'static str,
}

impl Mode {
    /// Os oito modos aprovados, na ordem de apresentação.
    pub const ALL: [Self; 8] = [
        Self::Minimal,
        Self::Focus,
        Self::Development,
        Self::Writing,
        Self::Review,
        Self::Worktree,
        Self::Debug,
        Self::Assisted,
    ];

    pub fn info(self) -> ModeInfo {
        let (id, name, purpose, long_flag, short_flag) = match self {
            Self::Minimal => (
                "minimal",
                "Minimalista",
                "Conteúdo e cursor em destaque, ferramentas sob demanda",
                "--minimal",
                "-m",
            ),
            Self::Focus => (
                "focus",
                "Foco",
                "Edição sem distrações, com contexto discreto",
                "--focus",
                "-f",
            ),
            Self::Development => (
                "dev",
                "Desenvolvimento",
                "Ambiente completo de programação",
                "--dev",
                "-d",
            ),
            Self::Writing => (
                "write",
                "Escrita",
                "Markdown, documentação e produção textual",
                "--write",
                "-w",
            ),
            Self::Review => (
                "review",
                "Revisão",
                "Diffs e revisão de alterações",
                "--review",
                "-r",
            ),
            Self::Worktree => (
                "worktree",
                "Worktree",
                "Branches, implementações paralelas, PRs e CI",
                "--worktree",
                "-t",
            ),
            Self::Debug => (
                "debug",
                "Depuração",
                "Execução, breakpoints e inspeção",
                "--debug",
                "-b",
            ),
            Self::Assisted => (
                "assist",
                "Assistido",
                "Desenvolvimento acompanhado por IA",
                "--assist",
                "-a",
            ),
        };
        ModeInfo {
            id,
            name,
            purpose,
            long_flag,
            short_flag,
        }
    }

    /// Modo correspondente a um argumento longo ou curto.
    pub fn from_flag(flag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| {
            let info = mode.info();
            info.long_flag == flag || info.short_flag == flag
        })
    }

    /// Modo correspondente a um identificador persistido. Valores desconhecidos
    /// devolvem `None` para que o chamador use o padrão.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.info().id == id)
    }

    /// Ferramentas disponíveis no modo (C.03).
    ///
    /// A paleta de comandos e a busca existem em todos os modos, para que
    /// qualquer ferramenta do modo possa ser acionada sob demanda.
    pub fn capabilities(self) -> Capabilities {
        use Capability::*;
        let specific: &[Capability] = match self {
            Self::Minimal => &[],
            Self::Focus => &[FileExplorer],
            Self::Development => &[
                FileExplorer,
                Outline,
                Diagnostics,
                Terminal,
                Tasks,
                Git,
                Diff,
            ],
            Self::Writing => &[FileExplorer, Outline, MarkdownPreview, WritingTools],
            Self::Review => &[FileExplorer, Diagnostics, Git, Diff, PullRequests],
            Self::Worktree => &[
                FileExplorer,
                Terminal,
                Tasks,
                Git,
                Diff,
                Worktrees,
                PullRequests,
            ],
            Self::Debug => &[FileExplorer, Diagnostics, Terminal, Tasks, Debugger],
            Self::Assisted => &[FileExplorer, Diagnostics, Diff, Assistant],
        };
        Capabilities::of(&[CommandPalette, Search]).union(Capabilities::of(specific))
    }

    /// Regiões visíveis por padrão (C.04). Avisos críticos aparecem em todos.
    pub fn default_regions(self) -> Regions {
        use Region::*;
        let specific: &[Region] = match self {
            Self::Minimal => &[],
            Self::Focus => &[StatusBar, LineNumbers],
            Self::Development => &[
                Tabs,
                StatusBar,
                LineNumbers,
                Breadcrumbs,
                ActivityBar,
                SidePanel,
                ToolPanel,
                BottomPanel,
            ],
            Self::Writing => &[Tabs, StatusBar, SidePanel],
            Self::Review => &[Tabs, StatusBar, LineNumbers, SidePanel, ToolPanel],
            Self::Worktree => &[
                Tabs,
                StatusBar,
                LineNumbers,
                ActivityBar,
                SidePanel,
                BottomPanel,
            ],
            Self::Debug => &[
                Tabs,
                StatusBar,
                LineNumbers,
                SidePanel,
                ToolPanel,
                BottomPanel,
            ],
            Self::Assisted => &[Tabs, StatusBar, LineNumbers, SidePanel, ToolPanel],
        };
        Regions::of(specific).with(Notices)
    }

    pub(crate) fn index(self) -> usize {
        self as usize
    }
}

/// Efeito de uma troca de modo (C.06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSwitch {
    pub from: Mode,
    pub to: Mode,
    /// Capacidades que passam a existir.
    pub gained: Capabilities,
    /// Capacidades que deixam de existir. Nenhuma tarefa em andamento é
    /// interrompida pela troca; cabe a cada ferramenta decidir o que fazer.
    pub lost: Capabilities,
}

impl ModeSwitch {
    pub(crate) fn new(from: Mode, to: Mode) -> Self {
        Self {
            from,
            to,
            gained: to.capabilities().difference(from.capabilities()),
            lost: from.capabilities().difference(to.capabilities()),
        }
    }

    /// Indica se o modo mudou.
    pub fn changed(&self) -> bool {
        self.from != self.to
    }
}
