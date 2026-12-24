//! Estado de um documento aberto: carregamento, alterações não salvas e
//! metadados (B.05, B.07, B.10, E.01, E.03, E.04 e E.12).

use super::{ids::DocumentId, path, store::FileStamp, store::StoreError};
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

    pub(crate) fn from_store(error: StoreError) -> Self {
        match error {
            StoreError::NotFound => Self::NotFound,
            StoreError::PermissionDenied => Self::PermissionDenied,
            StoreError::InvalidData => Self::InvalidData,
            StoreError::Conflict(_) | StoreError::Other => Self::Other,
        }
    }
}

/// Mudança feita no arquivo por outro programa (E.12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalChange {
    /// O arquivo existe, mas não corresponde à última leitura ou gravação.
    Modified(FileStamp),
    /// O arquivo foi removido.
    Deleted,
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
    key: Option<PathBuf>,
    untitled: Option<u32>,
    load: LoadState,
    revision: u64,
    saved_revision: u64,
    pinned: bool,
    read_only: bool,
    stamp: Option<FileStamp>,
    tracked: bool,
    external: Option<ExternalChange>,
}

impl DocumentState {
    pub(crate) fn untitled(id: DocumentId, number: u32) -> Self {
        Self {
            id,
            path: None,
            key: None,
            untitled: Some(number),
            load: LoadState::Ready,
            revision: 0,
            saved_revision: 0,
            pinned: false,
            read_only: false,
            stamp: None,
            tracked: false,
            external: None,
        }
    }

    pub(crate) fn from_path(id: DocumentId, path: PathBuf) -> Self {
        Self {
            key: Some(path::normalize(&path)),
            path: Some(path),
            untitled: None,
            load: LoadState::Loading,
            ..Self::untitled(id, 0)
        }
    }

    pub fn id(&self) -> DocumentId {
        self.id
    }

    /// Caminho de origem, preservado no formato nativo. `None` para documentos sem nome.
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Caminho normalizado usado para reconhecer o mesmo arquivo aberto duas vezes.
    pub fn key(&self) -> Option<&Path> {
        self.key.as_deref()
    }

    /// Número do documento sem nome, atribuído em ordem e nunca reutilizado na sessão.
    pub fn untitled_number(&self) -> Option<u32> {
        self.untitled
    }

    /// Nome para exibição: o nome do arquivo ou `Sem nome N`.
    pub fn display_name(&self) -> String {
        match (&self.path, self.untitled) {
            (Some(path), _) => {
                crate::security::paths::display(std::path::Path::new(&path::file_name(path)))
            }
            (None, Some(number)) => format!("Sem nome {number}"),
            (None, None) => String::from("Sem nome"),
        }
    }

    /// Aba fixada: fica no grupo inicial e não é fechada por "fechar outros" e "fechar todos".
    pub fn is_pinned(&self) -> bool {
        self.pinned
    }

    /// O armazenamento informou que o arquivo é somente leitura.
    pub fn is_read_only(&self) -> bool {
        self.read_only
    }

    /// Marca do arquivo na última leitura ou gravação.
    pub fn stamp(&self) -> Option<FileStamp> {
        self.stamp
    }

    /// Tamanho do arquivo na última leitura ou gravação.
    pub fn size(&self) -> Option<u64> {
        self.stamp.map(|stamp| stamp.len)
    }

    /// O documento foi lido ou gravado por um [`super::store::DocumentStore`],
    /// então sua marca serve de base para detectar mudanças externas.
    pub fn is_tracked(&self) -> bool {
        self.tracked
    }

    /// Mudança externa detectada e ainda não resolvida.
    pub fn external_change(&self) -> Option<ExternalChange> {
        self.external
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

    /// Descarta as alterações para recarregar: o conteúdo atual deixa de valer.
    pub(crate) fn discard_changes(&mut self) {
        self.saved_revision = self.revision;
    }

    pub(crate) fn set_path(&mut self, path: PathBuf) {
        self.key = Some(path::normalize(&path));
        self.path = Some(path);
        self.untitled = None;
    }

    pub(crate) fn set_pinned(&mut self, pinned: bool) {
        self.pinned = pinned;
    }

    pub(crate) fn set_file(&mut self, stamp: Option<FileStamp>, read_only: bool) {
        self.set_stamp(stamp);
        self.read_only = read_only;
    }

    pub(crate) fn set_stamp(&mut self, stamp: Option<FileStamp>) {
        self.stamp = stamp;
        self.tracked = true;
    }

    pub(crate) fn set_external(&mut self, change: Option<ExternalChange>) {
        self.external = change;
    }
}
