//! Capacidades lógicas oferecidas por cada modo (C.03).

use super::flags::{Flag, FlagSet};

/// Ferramenta lógica que um modo disponibiliza.
///
/// Uma capacidade indica que a ferramenta pode ser acionada no modo; ela não
/// inicia serviços, não aparece necessariamente na tela e não autoriza a
/// execução de ferramentas externas ou agentes. A implementação de cada
/// ferramenta pertence às frentes e bibliotecas correspondentes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Capability {
    CommandPalette,
    Search,
    FileExplorer,
    Outline,
    Diagnostics,
    Terminal,
    Tasks,
    Git,
    Diff,
    Worktrees,
    PullRequests,
    Debugger,
    MarkdownPreview,
    WritingTools,
    Assistant,
}

impl Capability {
    /// Identificador estável para persistência e diagnóstico.
    pub fn id(self) -> &'static str {
        match self {
            Self::CommandPalette => "command-palette",
            Self::Search => "search",
            Self::FileExplorer => "file-explorer",
            Self::Outline => "outline",
            Self::Diagnostics => "diagnostics",
            Self::Terminal => "terminal",
            Self::Tasks => "tasks",
            Self::Git => "git",
            Self::Diff => "diff",
            Self::Worktrees => "worktrees",
            Self::PullRequests => "pull-requests",
            Self::Debugger => "debugger",
            Self::MarkdownPreview => "markdown-preview",
            Self::WritingTools => "writing-tools",
            Self::Assistant => "assistant",
        }
    }
}

impl Flag for Capability {
    const ALL: &'static [Self] = &[
        Self::CommandPalette,
        Self::Search,
        Self::FileExplorer,
        Self::Outline,
        Self::Diagnostics,
        Self::Terminal,
        Self::Tasks,
        Self::Git,
        Self::Diff,
        Self::Worktrees,
        Self::PullRequests,
        Self::Debugger,
        Self::MarkdownPreview,
        Self::WritingTools,
        Self::Assistant,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Conjunto de capacidades.
pub type Capabilities = FlagSet<Capability>;
