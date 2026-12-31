//! Mapa de teclas do frontend TUI (K.02).
//!
//! Cada combinação vira uma [`Action`]: um comando registrado da Frente D, uma
//! operação de interface, uma edição ou um movimento do cursor. Nesta etapa só
//! existe o perfil clássico; os outros perfis usam o mesmo mapa até ganharem o
//! seu.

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
    Move {
        motion: Motion,
        extend: bool,
    },
    /// Alterna o foco entre o texto e o explorador.
    ToggleExplorerFocus,
    /// Atalho que fecha a sobreposição ou volta ao texto.
    Escape,
    /// Nova linha no texto, ou abre a linha do explorador.
    Enter,
    /// Edição do texto ativo (K.08).
    Edit(Edit),
    /// Salva o documento ativo; sem nome, pergunta o caminho.
    Save,
    /// Novo documento sem nome.
    NewDocument,
    /// Resolve uma mudança externa no documento ativo.
    Reload,
    KeepMine,
    /// Área de transferência (K.11).
    Copy,
    Cut,
    Paste,
    /// Busca no arquivo (L.1): abre a barra, próximo e anterior resultado.
    Find,
    /// Substituir no arquivo (L.2): abre a barra com a linha de substituição.
    Replace,
    FindNext,
    FindPrevious,
    /// F8 e Shift+F8: próximo e anterior diagnóstico (N.1).
    NextDiagnostic,
    PreviousDiagnostic,
    /// Alt+K: documentação do símbolo sob o cursor (N.2).
    Hover,
    /// F12: ir para a definição.
    Definition,
    /// Alt+B: voltar ao ponto de antes da definição.
    Back,
    /// Ctrl+Espaço: sugestões para completar (N.3).
    Complete,
    /// F2: renomear o símbolo sob o cursor (N.4).
    Rename,
    /// Busca no projeto (L.3): mostra o painel Busca.
    ProjectSearch,
    /// Abre a paleta com uma consulta inicial (`""` arquivos, `">"`
    /// comandos, `":"` linha).
    Palette(&'static str),
}

/// Edições do texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edit {
    Insert(char),
    Backspace,
    Delete,
    Indent,
    Outdent,
    Undo,
    Redo,
    SelectAll,
    DuplicateLines,
    MoveLinesUp,
    MoveLinesDown,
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
    let edit = |edit| Some(Action::Edit(edit));
    match (chord.key, ctrl, alt) {
        (Key::Char('q'), true, false) => command(ids::QUIT),
        (Key::Char('s'), true, false) => Some(Action::Save),
        (Key::Char('p'), true, false) if shift => Some(Action::Palette(">")),
        (Key::Char('p'), true, false) => Some(Action::Palette("")),
        (Key::Function(1), false, false) => Some(Action::Palette(">")),
        (Key::Char('g'), true, false) => Some(Action::Palette(":")),
        (Key::Char('f' | 'F'), true, false) if shift => Some(Action::ProjectSearch),
        (Key::Char('f'), false, true) => Some(Action::ProjectSearch),
        (Key::Char('f'), true, false) => Some(Action::Find),
        (Key::Char('h'), true, false) => Some(Action::Replace),
        (Key::Function(3), false, false) if shift => Some(Action::FindPrevious),
        (Key::Function(3), false, false) => Some(Action::FindNext),
        (Key::Function(8), false, false) if shift => Some(Action::PreviousDiagnostic),
        (Key::Function(8), false, false) => Some(Action::NextDiagnostic),
        (Key::Function(12), false, false) => Some(Action::Definition),
        (Key::Function(2), false, false) => Some(Action::Rename),
        (Key::Char('k'), false, true) => Some(Action::Hover),
        (Key::Char(' '), true, false) => Some(Action::Complete),
        (Key::Char('b'), false, true) => Some(Action::Back),
        (Key::Char('n'), true, false) => Some(Action::NewDocument),
        (Key::Char('r'), true, false) => Some(Action::Reload),
        (Key::Char('k'), true, false) => Some(Action::KeepMine),
        (Key::Char('z'), true, false) if shift => edit(Edit::Redo),
        (Key::Char('z'), true, false) => edit(Edit::Undo),
        (Key::Char('y'), true, false) => edit(Edit::Redo),
        (Key::Char('a'), true, false) => edit(Edit::SelectAll),
        (Key::Char('c'), true, false) => Some(Action::Copy),
        (Key::Char('x'), true, false) => Some(Action::Cut),
        (Key::Char('v'), true, false) => Some(Action::Paste),
        (Key::Char('d'), true, false) => edit(Edit::DuplicateLines),
        (Key::Up, false, true) => edit(Edit::MoveLinesUp),
        (Key::Down, false, true) => edit(Edit::MoveLinesDown),
        (Key::Backspace, false, false) => edit(Edit::Backspace),
        (Key::Delete, false, false) => edit(Edit::Delete),
        (Key::Tab, false, false) if shift => edit(Edit::Outdent),
        (Key::Tab, false, false) => edit(Edit::Indent),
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
        // Texto digitado não vira ação: chega depois, como `Event::Text`.
        _ => None,
    }
}

/// Ações que mudariam o texto: com a barra de busca aberta, são ignoradas.
/// Colar fica de fora porque vai para a consulta.
pub fn edits_text(action: &Action) -> bool {
    matches!(
        action,
        Action::Edit(_) | Action::Enter | Action::Cut | Action::Complete | Action::Rename
    ) && !matches!(
        action,
        Action::Edit(Edit::Undo | Edit::Redo | Edit::SelectAll)
    )
}

/// Atalhos mostrados na ajuda da barra de status.
pub const HINT: &str = "Ctrl+P arquivos · F1 comandos · Ctrl+F buscar · Ctrl+S salvar · Ctrl+Z desfazer · Ctrl+Q sair · Ctrl+E explorador";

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
    fn maps_typing_and_editing() {
        let plain = |key| Chord {
            key,
            modifiers: Modifiers::default(),
        };
        let shifted = |key| Chord {
            key,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        };
        // Letras não viram ação: o texto chega como `Event::Text`.
        assert_eq!(classic(plain(Key::Char('a'))), None);
        assert_eq!(classic(shifted(Key::Char('a'))), None);
        assert_eq!(classic(plain(Key::Char('ç'))), None);
        assert_eq!(
            classic(control(Key::Char('z'))),
            Some(Action::Edit(Edit::Undo))
        );
        assert_eq!(classic(control(Key::Char('s'))), Some(Action::Save));
        assert_eq!(
            classic(shifted(Key::Tab)),
            Some(Action::Edit(Edit::Outdent))
        );
        // Ctrl com uma letra sem atalho não digita nada.
        assert_eq!(classic(control(Key::Char('j'))), None);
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
        assert_eq!(classic(control(Key::Char('j'))), None);
    }
}
