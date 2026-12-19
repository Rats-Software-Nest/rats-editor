//! Separação entre estado persistente e temporário (B.11).

use super::{ids::SessionId, state::EditorState};
use crate::modes::Mode;
use std::path::PathBuf;

/// Parte do estado que pode sobreviver ao encerramento.
///
/// Contém apenas o modo, os caminhos dos documentos com origem em arquivo e a
/// posição do ativo entre eles. Ficam de fora, por serem temporários: ciclo de
/// vida, identificadores de sessão e de documentos, revisões, alterações não
/// salvas, falhas de carregamento, confirmações pendentes e documentos sem nome.
///
/// O snapshot é um valor em memória. Gravá-lo em disco cabe à integração com
/// `rats-config`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionSnapshot {
    pub mode: Option<Mode>,
    pub documents: Vec<PathBuf>,
    /// Índice em `documents` do documento ativo.
    pub active: Option<usize>,
}

impl EditorState {
    /// Extrai a parte persistente do estado.
    pub fn snapshot(&self) -> SessionSnapshot {
        let mut snapshot = SessionSnapshot {
            mode: Some(self.mode()),
            ..SessionSnapshot::default()
        };
        for document in self.documents() {
            if let Some(path) = document.path() {
                if self.active() == Some(document.id()) {
                    snapshot.active = Some(snapshot.documents.len());
                }
                snapshot.documents.push(path.to_path_buf());
            }
        }
        snapshot
    }

    /// Cria uma sessão nova em `Starting` a partir de um snapshot.
    ///
    /// Cada caminho volta como documento em `Loading`, com identificador novo e
    /// sem alterações. O modo do snapshot vale apenas se `mode` for `None`, de
    /// modo que uma seleção explícita no lançamento tenha precedência. Um índice
    /// de ativo fora do intervalo é ignorado.
    pub fn restore(session: SessionId, mode: Option<Mode>, snapshot: SessionSnapshot) -> Self {
        let mode = mode.or(snapshot.mode).unwrap_or(Mode::Minimal);
        let mut state = Self::new(session, mode);
        let ids: Vec<_> = snapshot
            .documents
            .into_iter()
            .map(|path| state.push_restored(path))
            .collect();
        state.set_active_restored(snapshot.active.and_then(|index| ids.get(index).copied()));
        state
    }
}
