//! Notificações (G.06).

use crate::config::{Issue, Source};
use std::collections::VecDeque;

/// Gravidade de uma notificação.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Info,
    Warning,
    Error,
}

/// Identificador de notificação, nunca reutilizado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotificationId(u64);

/// Mensagem curta para o usuário.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notification {
    pub id: NotificationId,
    pub level: Level,
    pub message: String,
    /// Notificações persistentes só saem quando o usuário as dispensa; as
    /// demais podem ser ocultadas pelo frontend depois de um tempo.
    pub sticky: bool,
}

/// Central de notificações.
///
/// Guarda até [`NOTIFICATION_LIMIT`] notificações. Ao passar do limite, a mais
/// antiga de menor gravidade sai primeiro, para que um erro não seja
/// empurrado para fora por avisos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Notifications {
    items: VecDeque<Notification>,
    last_id: u64,
}

/// Quantidade máxima de notificações guardadas.
pub const NOTIFICATION_LIMIT: usize = 50;

impl Notifications {
    /// Acrescenta uma notificação. Erros são sempre persistentes.
    pub fn push(&mut self, level: Level, message: impl Into<String>) -> NotificationId {
        self.last_id += 1;
        let id = NotificationId(self.last_id);
        self.items.push_back(Notification {
            id,
            level,
            message: message.into(),
            sticky: level == Level::Error,
        });
        if self.items.len() > NOTIFICATION_LIMIT {
            let lowest = self.items.iter().map(|n| n.level).min().expect("não vazio");
            let position = self
                .items
                .iter()
                .position(|n| n.level == lowest)
                .expect("existe");
            self.items.remove(position);
        }
        id
    }

    /// Avisos para os problemas encontrados ao resolver a configuração. A
    /// mensagem cita a chave e o motivo, nunca o valor recusado.
    pub fn push_settings_issues(&mut self, issues: &[Issue]) -> Vec<NotificationId> {
        issues
            .iter()
            .map(|issue| {
                let origin = match issue.source {
                    Source::Default => "padrão",
                    Source::User => "usuário",
                    Source::Workspace => "workspace",
                    Source::Launch => "linha de comando",
                };
                let message = format!(
                    "Configuração ignorada ({origin}): {} — {}",
                    issue.key, issue.error
                );
                self.push(Level::Warning, message)
            })
            .collect()
    }

    /// Remove uma notificação. Devolve `false` se ela não existe.
    pub fn dismiss(&mut self, id: NotificationId) -> bool {
        let before = self.items.len();
        self.items.retain(|n| n.id != id);
        self.items.len() != before
    }

    /// Remove todas as notificações.
    pub fn clear(&mut self) -> bool {
        let changed = !self.items.is_empty();
        self.items.clear();
        changed
    }

    /// Notificações da mais antiga para a mais recente.
    pub fn items(&self) -> impl Iterator<Item = &Notification> {
        self.items.iter()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Quantidade por gravidade, para a barra de status.
    pub fn count(&self, level: Level) -> usize {
        self.items.iter().filter(|n| n.level == level).count()
    }
}
