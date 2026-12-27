//! Verificação de alterações feitas fora do editor (I.05, decisão 5 do plano).
//!
//! Em vez de um observador do sistema de arquivos, o editor compara as marcas
//! dos arquivos abertos quando a janela ganha foco e, enquanto está em uso, a
//! cada [`DEFAULT_INTERVAL`]. A comparação só lê metadados.

use rte_core::app::{DocumentId, EditorState, ExternalChange, StateError, store::DocumentStore};
use std::time::{Duration, Instant};

/// Intervalo padrão entre verificações periódicas.
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(2);

/// Agenda das verificações.
#[derive(Debug, Clone)]
pub struct ExternalChecks {
    interval: Duration,
    last: Option<Instant>,
}

/// Documentos cuja situação mudou numa verificação.
pub type Changes = Vec<(DocumentId, Option<ExternalChange>)>;

impl ExternalChecks {
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            last: None,
        }
    }

    /// A verificação periódica deve rodar em `now`.
    pub fn is_due(&self, now: Instant) -> bool {
        self.last
            .is_none_or(|last| now.saturating_duration_since(last) >= self.interval)
    }

    /// Verifica se o intervalo passou; caso contrário, não faz nada.
    pub fn tick(
        &mut self,
        state: &mut EditorState,
        store: &mut dyn DocumentStore,
        now: Instant,
    ) -> Result<Changes, StateError> {
        if !self.is_due(now) {
            return Ok(Vec::new());
        }
        self.check(state, store, now)
    }

    /// Verifica agora, como ao ganhar foco, e reinicia o intervalo.
    pub fn check(
        &mut self,
        state: &mut EditorState,
        store: &mut dyn DocumentStore,
        now: Instant,
    ) -> Result<Changes, StateError> {
        self.last = Some(now);
        state.check_external(store)
    }
}

impl Default for ExternalChecks {
    fn default() -> Self {
        Self::new(DEFAULT_INTERVAL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::FsStore;
    use rte_core::{
        app::{LoadOutcome, SessionId},
        modes::Mode,
    };

    #[test]
    fn detects_changes_on_focus_and_interval() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "um").unwrap();
        let mut store = FsStore::new();
        let mut state = EditorState::new(SessionId::generate(), Mode::Minimal);
        state.start().unwrap();
        let id = state.open_path(&path).unwrap();
        assert!(matches!(
            state.load(&mut store, id).unwrap(),
            LoadOutcome::Loaded(_)
        ));

        let mut checks = ExternalChecks::new(Duration::from_secs(10));
        let start = Instant::now();
        assert!(
            checks
                .check(&mut state, &mut store, start)
                .unwrap()
                .is_empty()
        );

        std::fs::write(&path, "outro programa mudou").unwrap();
        assert!(
            checks
                .tick(&mut state, &mut store, start + Duration::from_secs(1))
                .unwrap()
                .is_empty()
        );
        let changes = checks
            .tick(&mut state, &mut store, start + Duration::from_secs(10))
            .unwrap();
        assert!(
            matches!(changes.as_slice(), [(changed, Some(ExternalChange::Modified(_)))] if *changed == id)
        );

        std::fs::remove_file(&path).unwrap();
        let changes = checks
            .check(&mut state, &mut store, start + Duration::from_secs(11))
            .unwrap();
        assert_eq!(changes, vec![(id, Some(ExternalChange::Deleted))]);
    }
}
