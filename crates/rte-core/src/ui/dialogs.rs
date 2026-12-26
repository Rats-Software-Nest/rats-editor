//! Diálogos (G.07).

use crate::app::{Confirmation, Decision, DestructiveAction, EditorState};
use std::collections::VecDeque;

/// Resposta associada a um botão.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    /// Resposta a uma confirmação destrutiva.
    Decision(Decision),
    /// Fecha um diálogo informativo.
    Acknowledge,
}

/// Botão de diálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    pub label: &'static str,
    pub response: Response,
}

/// Origem do diálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogKind {
    /// Confirmação pendente no estado central. A resposta deve ir para
    /// `EditorState::confirm` com o mesmo token.
    Confirmation(Confirmation),
    /// Mensagem informativa da fila da interface.
    Message,
}

/// Diálogo pronto para o frontend apresentar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub kind: DialogKind,
    pub title: String,
    pub message: String,
    /// Botões na ordem de apresentação.
    pub buttons: Vec<Button>,
    /// Índice do botão acionado por Enter. Em confirmações destrutivas é
    /// sempre o que cancela.
    pub default_button: usize,
}

impl Dialog {
    /// Diálogo de uma confirmação destrutiva, citando os documentos afetados.
    pub fn confirmation(confirmation: &Confirmation, state: &EditorState) -> Self {
        let names: Vec<_> = confirmation
            .affected
            .iter()
            .filter_map(|&id| state.document(id))
            .map(|document| document.display_name())
            .collect();
        let (title, discard) = match confirmation.action {
            DestructiveAction::CloseDocument(_) => ("Fechar documento", "Fechar sem salvar"),
            DestructiveAction::CloseOthers(_) => ("Fechar os outros", "Fechar sem salvar"),
            DestructiveAction::CloseAll => ("Fechar todos", "Fechar sem salvar"),
            DestructiveAction::Reload(_) => ("Recarregar do disco", "Descartar e recarregar"),
            DestructiveAction::Quit => ("Sair do editor", "Sair sem salvar"),
        };
        let message = match names.as_slice() {
            [] => "Não há alterações a perder.".to_owned(),
            [one] => format!("As alterações em {one} serão perdidas."),
            many => format!(
                "As alterações em {} documentos serão perdidas: {}.",
                many.len(),
                many.join(", ")
            ),
        };
        Self {
            kind: DialogKind::Confirmation(confirmation.clone()),
            title: title.to_owned(),
            message,
            buttons: vec![
                Button {
                    label: discard,
                    response: Response::Decision(Decision::Discard),
                },
                Button {
                    label: "Cancelar",
                    response: Response::Decision(Decision::Cancel),
                },
            ],
            default_button: 1,
        }
    }

    /// Diálogo informativo com um único botão.
    pub fn message(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            kind: DialogKind::Message,
            title: title.into(),
            message: message.into(),
            buttons: vec![Button {
                label: "OK",
                response: Response::Acknowledge,
            }],
            default_button: 0,
        }
    }
}

/// Fila de diálogos informativos. A confirmação pendente do estado central
/// sempre passa à frente deles.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialogQueue {
    messages: VecDeque<Dialog>,
}

impl DialogQueue {
    pub(crate) fn push(&mut self, dialog: Dialog) {
        self.messages.push_back(dialog);
    }

    /// Diálogo a apresentar agora.
    pub fn current(&self, state: &EditorState) -> Option<Dialog> {
        state
            .pending_confirmation()
            .map(|confirmation| Dialog::confirmation(confirmation, state))
            .or_else(|| self.messages.front().cloned())
    }

    pub(crate) fn acknowledge(&mut self) -> bool {
        self.messages.pop_front().is_some()
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
}
