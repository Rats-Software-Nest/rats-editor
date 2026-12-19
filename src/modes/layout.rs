//! Visibilidade lógica das regiões e contexto por modo (C.04 e C.07).

use super::{
    Mode,
    flags::{Flag, FlagSet},
};

/// Região lógica da interface. A disposição visual pertence ao frontend e ao
/// futuro `rats-layout`; aqui se decide apenas se a região aparece.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Region {
    /// Avisos críticos: alterações não salvas, tarefas em execução e erros.
    /// Nenhum modo nem preferência pode ocultá-la.
    Notices,
    Tabs,
    StatusBar,
    LineNumbers,
    Breadcrumbs,
    ActivityBar,
    /// Painel lateral esquerdo (explorador, controle de versão).
    SidePanel,
    /// Painel de ferramentas à direita (estrutura, prévia, assistente).
    ToolPanel,
    /// Painel inferior (terminal, tarefas, saída).
    BottomPanel,
}

impl Region {
    /// Identificador estável para persistência e diagnóstico.
    pub fn id(self) -> &'static str {
        match self {
            Self::Notices => "notices",
            Self::Tabs => "tabs",
            Self::StatusBar => "status-bar",
            Self::LineNumbers => "line-numbers",
            Self::Breadcrumbs => "breadcrumbs",
            Self::ActivityBar => "activity-bar",
            Self::SidePanel => "side-panel",
            Self::ToolPanel => "tool-panel",
            Self::BottomPanel => "bottom-panel",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|region| region.id() == id)
    }

    /// Regiões que nunca podem ser ocultadas.
    pub fn is_locked(self) -> bool {
        self == Self::Notices
    }
}

impl Flag for Region {
    const ALL: &'static [Self] = &[
        Self::Notices,
        Self::Tabs,
        Self::StatusBar,
        Self::LineNumbers,
        Self::Breadcrumbs,
        Self::ActivityBar,
        Self::SidePanel,
        Self::ToolPanel,
        Self::BottomPanel,
    ];

    fn index(self) -> u32 {
        self as u32
    }
}

/// Conjunto de regiões.
pub type Regions = FlagSet<Region>;

/// Preferência de visibilidade que difere do padrão de um modo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutOverride {
    pub mode: Mode,
    pub region: Region,
    pub visible: bool,
}

/// Modo corrente e ajustes de visibilidade de cada modo.
///
/// Os ajustes ficam guardados por modo: ao voltar para um modo, o usuário
/// reencontra as regiões como as deixou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeState {
    current: Mode,
    shown: [Regions; Mode::ALL.len()],
    hidden: [Regions; Mode::ALL.len()],
}

impl ModeState {
    pub fn new(mode: Mode) -> Self {
        Self {
            current: mode,
            shown: [Regions::empty(); Mode::ALL.len()],
            hidden: [Regions::empty(); Mode::ALL.len()],
        }
    }

    pub fn current(&self) -> Mode {
        self.current
    }

    pub(crate) fn set_current(&mut self, mode: Mode) {
        self.current = mode;
    }

    /// Regiões visíveis num modo: o padrão do modo com os ajustes do usuário.
    pub fn visible_regions(&self, mode: Mode) -> Regions {
        let index = mode.index();
        mode.default_regions()
            .union(self.shown[index])
            .difference(self.hidden[index])
    }

    pub fn is_visible(&self, region: Region) -> bool {
        self.visible_regions(self.current).contains(region)
    }

    /// Ajusta uma região de um modo. Devolve `false`, sem mudar nada, para uma
    /// região bloqueada que se tentou ocultar.
    pub(crate) fn set_visible(&mut self, mode: Mode, region: Region, visible: bool) -> bool {
        if region.is_locked() && !visible {
            return false;
        }
        let index = mode.index();
        let default = mode.default_regions().contains(region);
        self.shown[index] = self.shown[index].without(region);
        self.hidden[index] = self.hidden[index].without(region);
        match (default, visible) {
            (false, true) => self.shown[index] = self.shown[index].with(region),
            (true, false) => self.hidden[index] = self.hidden[index].with(region),
            _ => {}
        }
        true
    }

    /// Descarta os ajustes de um modo.
    pub(crate) fn reset(&mut self, mode: Mode) {
        self.shown[mode.index()] = Regions::empty();
        self.hidden[mode.index()] = Regions::empty();
    }

    /// Ajustes que diferem dos padrões, por modo e região.
    pub fn overrides(&self) -> Vec<LayoutOverride> {
        Mode::ALL
            .iter()
            .flat_map(|&mode| {
                let shown = self.shown[mode.index()]
                    .iter()
                    .map(move |region| (mode, region, true));
                let hidden = self.hidden[mode.index()]
                    .iter()
                    .map(move |region| (mode, region, false));
                shown.chain(hidden)
            })
            .map(|(mode, region, visible)| LayoutOverride {
                mode,
                region,
                visible,
            })
            .collect()
    }
}
