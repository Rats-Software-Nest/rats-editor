#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keymap {
    Classic,
    Vim,
    Helix,
    Emacs,
    Custom,
}

impl Keymap {
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "classic" => Self::Classic,
            "vim" => Self::Vim,
            "helix" => Self::Helix,
            "emacs" => Self::Emacs,
            "custom" => Self::Custom,
            _ => return None,
        })
    }
}
