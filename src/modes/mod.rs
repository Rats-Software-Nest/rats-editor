#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

impl Mode {
    pub fn from_flag(flag: &str) -> Option<Self> {
        Some(match flag {
            "--minimal" | "-m" => Self::Minimal,
            "--focus" | "-f" => Self::Focus,
            "--dev" | "-d" => Self::Development,
            "--write" | "-w" => Self::Writing,
            "--review" | "-r" => Self::Review,
            "--worktree" | "-t" => Self::Worktree,
            "--debug" | "-b" => Self::Debug,
            "--assist" | "-a" => Self::Assisted,
            _ => return None,
        })
    }
}
