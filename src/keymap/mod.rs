#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keymap {
    Classic,
    Vim,
    Helix,
    Emacs,
    Custom,
}

impl Keymap {
    /// Os cinco perfis, na ordem de apresentação.
    pub const ALL: [Self; 5] = [
        Self::Classic,
        Self::Vim,
        Self::Helix,
        Self::Emacs,
        Self::Custom,
    ];

    /// Identificador estável, igual ao valor aceito por `--keymap`.
    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Vim => "vim",
            Self::Helix => "helix",
            Self::Emacs => "emacs",
            Self::Custom => "custom",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|keymap| keymap.id() == value)
    }
}
