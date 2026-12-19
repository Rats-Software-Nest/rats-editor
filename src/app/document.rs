//! Estado de um documento aberto: carregamento e alterações não salvas
//! (B.05, B.07 e B.10).

use super::ids::DocumentId;
use std::{
    fmt, io,
    path::{Path, PathBuf},
};

/// Motivo de falha de carregamento, sem caminho nem mensagem do sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadFailure {
    NotFound,
    PermissionDenied,
    InvalidData,
    Other,
}

impl LoadFailure {
    /// Classifica um erro de E/S. A causa detalhada fica com o chamador.
    pub fn from_io(kind: io::ErrorKind) -> Self {
        match kind {
            io::ErrorKind::NotFound => Self::NotFound,
            io::ErrorKind::PermissionDenied => Self::PermissionDenied,
            io::ErrorKind::InvalidData => Self::InvalidData,
            _ => Self::Other,
        }
    }
}

impl fmt::Display for LoadFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "o arquivo não foi encontrado",
            Self::PermissionDenied => "permissão negada",
            Self::InvalidData => "o conteúdo não pôde ser interpretado",
            Self::Other => "falha de leitura",
        })
    }
}

/// Situação do conteúdo de um documento.
///
/// Transições válidas: `Loading → Ready`, `Loading → Failed` e
/// `Failed → Loading` (nova tentativa).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadState {
    Loading,
    Ready,
    Failed(LoadFailure),
}

/// Documento conhecido pelo estado central.
///
/// O conteúdo textual pertence ao futuro `rats-text`. Aqui ficam apenas a
/// identidade, a origem, o carregamento e as revisões que indicam alterações
/// não salvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentState {
    id: DocumentId,
    path: Option<PathBuf>,
    load: LoadState,
    revision: u64,
    saved_revision: u64,
}

impl DocumentState {
    pub(crate) fn untitled(id: DocumentId) -> Self {
        Self {
            id,
            path: None,
            load: LoadState::Ready,
            revision: 0,
            saved_revision: 0,
        }
    }

    pub(crate) fn from_path(id: DocumentId, path: PathBuf) -> Self {
        Self {
            path: Some(path),
            load: LoadState::Loading,
            ..Self::untitled(id)
        }
    }

    pub fn id(&self) -> DocumentId {
        self.id
    }

    /// Caminho de origem, preservado no formato nativo. `None` para documentos sem nome.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    pub fn load_state(&self) -> LoadState {
        self.load
    }

    pub fn is_ready(&self) -> bool {
        self.load == LoadState::Ready
    }

    /// Revisão atual, incrementada a cada edição registrada.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Revisão confirmada pelo último salvamento.
    pub fn saved_revision(&self) -> u64 {
        self.saved_revision
    }

    /// Indica alterações posteriores ao último salvamento confirmado.
    pub fn is_modified(&self) -> bool {
        self.revision != self.saved_revision
    }

    pub(crate) fn set_load(&mut self, load: LoadState) {
        self.load = load;
    }

    pub(crate) fn record_edit(&mut self) -> u64 {
        self.revision += 1;
        self.revision
    }

    pub(crate) fn mark_saved(&mut self, revision: u64) {
        self.saved_revision = self.saved_revision.max(revision);
    }
}
