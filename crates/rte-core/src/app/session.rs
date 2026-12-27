//! Separação entre estado persistente e temporário (B.11) e contrato de
//! restauração dos modos (C.10).

use super::{ids::SessionId, state::EditorState};
use crate::modes::{LayoutOverride, Mode};
use std::path::PathBuf;

/// Parte do estado que pode sobreviver ao encerramento.
///
/// Contém apenas o modo, os ajustes de visibilidade de cada modo, os caminhos
/// dos documentos com origem em arquivo e a posição do ativo entre eles. Ficam de fora, por serem temporários: ciclo de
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
    /// Regiões que o usuário mostrou ou ocultou, por modo.
    pub layouts: Vec<LayoutOverride>,
    /// Índices em `documents` das abas fixadas.
    pub pinned: Vec<usize>,
}

impl EditorState {
    /// Extrai a parte persistente do estado.
    pub fn snapshot(&self) -> SessionSnapshot {
        let mut snapshot = SessionSnapshot {
            mode: Some(self.mode()),
            layouts: self.modes().overrides(),
            ..SessionSnapshot::default()
        };
        for document in self.documents() {
            if let Some(path) = document.path() {
                if self.active() == Some(document.id()) {
                    snapshot.active = Some(snapshot.documents.len());
                }
                if document.is_pinned() {
                    snapshot.pinned.push(snapshot.documents.len());
                }
                snapshot.documents.push(path.to_path_buf());
            }
        }
        snapshot
    }

    /// Aplica ajustes de visibilidade de configuração ou de snapshot. Ajustes
    /// que ocultariam região bloqueada são ignorados.
    pub fn apply_layout(&mut self, layouts: &[LayoutOverride]) {
        for layout in layouts {
            self.modes_mut()
                .set_visible(layout.mode, layout.region, layout.visible);
        }
    }

    /// Cria uma sessão nova em `Starting` a partir de um snapshot.
    ///
    /// Cada caminho volta como documento em `Loading`, com identificador novo e
    /// sem alterações. O modo do snapshot vale apenas se `mode` for `None`, de
    /// modo que uma seleção explícita no lançamento tenha precedência. Os ajustes
    /// de visibilidade de todos os modos são restaurados mesmo nesse caso. Um
    /// índice de ativo ou de aba fixada fora do intervalo, um ajuste que oculte
    /// região bloqueada e caminhos repetidos são ignorados.
    pub fn restore(session: SessionId, mode: Option<Mode>, snapshot: SessionSnapshot) -> Self {
        let mode = mode.or(snapshot.mode).unwrap_or(Mode::Minimal);
        let mut state = Self::new(session, mode);
        state.apply_layout(&snapshot.layouts);
        let ids: Vec<_> = snapshot
            .documents
            .into_iter()
            .map(|path| state.push_restored(path))
            .collect();
        for index in snapshot.pinned {
            if let Some(&id) = ids.get(index) {
                state.pin(id).expect("documento restaurado existe");
            }
        }
        state.set_active_restored(snapshot.active.and_then(|index| ids.get(index).copied()));
        state
    }
}
