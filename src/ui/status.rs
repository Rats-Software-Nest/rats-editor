//! Barra de status (G.08).

use super::notifications::{Level, Notifications};
use crate::{
    app::{EditorState, ExternalChange, LoadState},
    config::Preferences,
};

/// Lado da barra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alignment {
    Left,
    Right,
}

/// Item da barra de status, com identificador estável para que a barra possa
/// ser configurada no futuro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusItem {
    pub id: &'static str,
    pub text: String,
    pub alignment: Alignment,
}

/// Monta os itens da barra a partir do estado. Itens sem conteúdo não
/// aparecem.
pub fn status_items(
    state: &EditorState,
    preferences: &Preferences,
    notifications: &Notifications,
) -> Vec<StatusItem> {
    let mut items = Vec::new();
    let mut add = |id, text: String, alignment| {
        items.push(StatusItem {
            id,
            text,
            alignment,
        });
    };
    add("mode", state.mode().info().name.to_owned(), Alignment::Left);
    if let Some(document) = state.active_document() {
        let mut text = document.display_name();
        if document.is_modified() {
            text.push_str(" ●");
        }
        add("document", text, Alignment::Left);
        let condition = match (document.load_state(), document.external_change()) {
            (LoadState::Loading, _) => Some("carregando"),
            (LoadState::Failed(_), _) => Some("falha ao abrir"),
            (_, Some(ExternalChange::Deleted)) => Some("apagado fora do editor"),
            (_, Some(ExternalChange::Modified(_))) => Some("alterado fora do editor"),
            _ if document.is_read_only() => Some("somente leitura"),
            _ => None,
        };
        if let Some(condition) = condition {
            add("document-state", condition.to_owned(), Alignment::Left);
        }
    }
    let unsaved = state.unsaved().len();
    if unsaved > 0 {
        let noun = if unsaved == 1 {
            "não salvo"
        } else {
            "não salvos"
        };
        add("unsaved", format!("{unsaved} {noun}"), Alignment::Right);
    }
    let errors = notifications.count(Level::Error);
    let warnings = notifications.count(Level::Warning);
    if errors + warnings > 0 {
        add(
            "notifications",
            format!("{errors} erros, {warnings} avisos"),
            Alignment::Right,
        );
    }
    add(
        "keymap",
        preferences.keymap.id().to_owned(),
        Alignment::Right,
    );
    items
}
