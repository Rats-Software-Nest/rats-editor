/// Frontend solicitado para apresentar o estado da aplicação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    Tui,
    Gui,
}

impl Presentation {
    pub const ALL: [Self; 2] = [Self::Tui, Self::Gui];

    /// Identificador estável para configuração (`tui` ou `gui`).
    pub fn id(self) -> &'static str {
        match self {
            Self::Tui => "tui",
            Self::Gui => "gui",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|presentation| presentation.id() == id)
    }

    /// Inicializa o frontend; em caso de falha devolve o frontend indisponível.
    pub(crate) fn initialize(self) -> Result<(), Self> {
        Err(self)
    }
}
