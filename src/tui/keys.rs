//! Mapa de teclas do frontend TUI (K.02).
//!
//! Cada combinação vira uma [`Action`]: um comando registrado da Frente D, uma
//! operação de interface ou um movimento do cursor. Nesta etapa só existe o
//! perfil clássico; os outros perfis usam o mesmo mapa até ganharem o seu.

use rats_input::{Chord, Key, Modifiers};
use rte_core::{
    commands::{Argument, Invocation, ids},
    modes::Region,
};

/// Movimento do cursor no texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Left,
    Right,
    Up,
    Down,
    WordLeft,
    WordRight,
    LineStart,
    LineEnd,
    PageUp,
    PageDown,
    DocumentStart,
    DocumentEnd,
}

/// O que uma tecla faz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Comando registrado, executado pelo registro de comandos.
    Command(Invocation),
    /// Move o cursor; com `extend`, estende a seleção.
    Move { motion: Motion, extend: bool },
    /// Alterna o foco entre o texto e o explorador.
    ToggleExplorerFocus,
    /// Atalho que fecha a sobreposição ou volta ao texto.
    Escape,
    /// Confirma a linha do explorador (abre arquivo ou expande pasta).
    Enter,
}

/// Ação da combinação no perfil clássico.
pub fn classic(chord: Chord) -> Option<Action> {
    let Modifiers {
        shift,
        control: ctrl,
        alt,
        super_key: _,
    } = chord.modifiers;
    let command = |id| Some(Action::Command(Invocation::new(id)));
    let movement = |motion| {
        Some(Action::Move {
            motion,
            extend: shift,
        })
    };
    match (chord.key, ctrl, alt) {
        (Key::Char('q'), true, false) => command(ids::QUIT),
        (Key::Char('w'), true, false) => command(ids::CLOSE_DOCUMENT),
        (Key::Char('b'), true, false) => Some(Action::Command(
            Invocation::new(ids::TOGGLE_REGION).with(Argument::Region(Region::SidePanel)),
        )),
        (Key::Char('e'), true, false) => Some(Action::ToggleExplorerFocus),
        (Key::PageDown, true, false) | (Key::Right, false, true) => command(ids::NEXT_DOCUMENT),
        (Key::PageUp, true, false) | (Key::Left, false, true) => command(ids::PREVIOUS_DOCUMENT),
        (Key::Tab, true, false) if !shift => command(ids::NEXT_DOCUMENT),
        (Key::Tab, true, false) => command(ids::PREVIOUS_DOCUMENT),
        (Key::Function(n @ 1..=8), false, true) => command(match n {
            1 => ids::MODE_MINIMAL,
            2 => ids::MODE_FOCUS,
            3 => ids::MODE_DEV,
            4 => ids::MODE_WRITE,
            5 => ids::MODE_REVIEW,
            6 => ids::MODE_WORKTREE,
            7 => ids::MODE_DEBUG,
            _ => ids::MODE_ASSIST,
        }),
        (Key::Left, true, false) => movement(Motion::WordLeft),
        (Key::Right, true, false) => movement(Motion::WordRight),
        (Key::Home, true, false) => movement(Motion::DocumentStart),
        (Key::End, true, false) => movement(Motion::DocumentEnd),
        (Key::Left, false, false) => movement(Motion::Left),
        (Key::Right, false, false) => movement(Motion::Right),
        (Key::Up, false, false) => movement(Motion::Up),
        (Key::Down, false, false) => movement(Motion::Down),
        (Key::Home, false, false) => movement(Motion::LineStart),
        (Key::End, false, false) => movement(Motion::LineEnd),
        (Key::PageUp, false, false) => movement(Motion::PageUp),
        (Key::PageDown, false, false) => movement(Motion::PageDown),
        (Key::Escape, false, false) => Some(Action::Escape),
        (Key::Enter, false, false) => Some(Action::Enter),
        _ => None,
    }
}

/// Atalhos mostrados na ajuda da barra de status.
pub const HINT: &str = "Ctrl+Q sair · Ctrl+W fechar · Ctrl+B lateral · Ctrl+E explorador";

#[cfg(test)]
mod tests {
    use super::*;

    fn control(key: Key) -> Chord {
        Chord {
            key,
            modifiers: Modifiers {
                control: true,
                ..Modifiers::default()
            },
        }
    }

    #[test]
    fn maps_commands_and_motions() {
        assert_eq!(
            classic(control(Key::Char('q'))),
            Some(Action::Command(Invocation::new(ids::QUIT)))
        );
        let shift_down = Chord {
            key: Key::Down,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        };
        assert_eq!(
            classic(shift_down),
            Some(Action::Move {
                motion: Motion::Down,
                extend: true
            })
        );
        assert_eq!(classic(control(Key::Char('z'))), None);
    }
}
