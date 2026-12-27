//! Contrato de leitura e salvamento de documentos (E.11) e implementação
//! simulada para testes (E.13).

use std::{
    collections::HashMap,
    fmt,
    path::{Path, PathBuf},
};

/// Marca de versão de um arquivo no armazenamento.
///
/// Dois valores iguais indicam que o arquivo não mudou entre as consultas. Um
/// adaptador de sistema de arquivos pode compor a data de modificação em
/// nanossegundos e o tamanho; o editor só compara as marcas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileStamp {
    pub modified: u128,
    pub len: u64,
}

/// Condição que o arquivo precisa atender para que a gravação aconteça.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expectation {
    /// O arquivo deve estar como na última leitura ou gravação.
    Unchanged(FileStamp),
    /// O arquivo não deve existir.
    Absent,
    /// Grava em qualquer caso, como num "salvar como" já confirmado.
    Any,
}

/// Falha de armazenamento, sem caminho nem mensagem do sistema.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreError {
    NotFound,
    PermissionDenied,
    InvalidData,
    /// O arquivo mudou fora do editor; traz a marca atual (`None` se foi removido).
    Conflict(Option<FileStamp>),
    Other,
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "o arquivo não foi encontrado",
            Self::PermissionDenied => "permissão negada",
            Self::InvalidData => "o conteúdo não pôde ser interpretado",
            Self::Conflict(_) => "o arquivo foi alterado fora do editor",
            Self::Other => "falha de armazenamento",
        })
    }
}

impl std::error::Error for StoreError {}

/// Conteúdo lido e informações do arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    /// Bytes do arquivo. Interpretar codificação e manter o texto cabe ao `rats-text`.
    pub content: Vec<u8>,
    pub stamp: FileStamp,
    pub read_only: bool,
}

/// Armazenamento de onde documentos são lidos e onde são salvos.
///
/// O estado do editor não acessa disco: os fluxos de carregamento, salvamento
/// e verificação de mudanças externas recebem uma implementação deste
/// contrato. Um adaptador de sistema de arquivos e [`MemoryStore`] implementam
/// a mesma interface.
pub trait DocumentStore {
    fn read(&mut self, path: &Path) -> Result<Loaded, StoreError>;

    /// Grava o conteúdo se `expectation` for atendida e devolve a nova marca.
    /// Se não for, devolve [`StoreError::Conflict`] sem gravar.
    fn write(
        &mut self,
        path: &Path,
        content: &[u8],
        expectation: Expectation,
    ) -> Result<FileStamp, StoreError>;

    /// Marca atual do arquivo, ou `None` se ele não existe.
    fn stamp(&mut self, path: &Path) -> Result<Option<FileStamp>, StoreError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    content: Vec<u8>,
    stamp: FileStamp,
    read_only: bool,
}

/// Armazenamento em memória para testes e simulações.
///
/// Cada gravação avança um relógio lógico, de modo que toda mudança produz uma
/// marca nova. Métodos auxiliares simulam alterações feitas por outro programa.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryStore {
    entries: HashMap<PathBuf, Entry>,
    clock: u128,
    denied: Vec<PathBuf>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Cria ou substitui um arquivo, como se outro programa o gravasse.
    pub fn put(&mut self, path: impl Into<PathBuf>, content: impl Into<Vec<u8>>) -> FileStamp {
        let content = content.into();
        let stamp = self.tick(&content);
        self.entries.insert(
            path.into(),
            Entry {
                content,
                stamp,
                read_only: false,
            },
        );
        stamp
    }

    /// Marca um arquivo como somente leitura.
    pub fn set_read_only(&mut self, path: &Path, read_only: bool) {
        if let Some(entry) = self.entries.get_mut(path) {
            entry.read_only = read_only;
        }
    }

    /// Faz toda leitura e gravação nesse caminho falhar com permissão negada.
    pub fn deny(&mut self, path: impl Into<PathBuf>) {
        self.denied.push(path.into());
    }

    /// Remove um arquivo, como se outro programa o apagasse.
    pub fn remove(&mut self, path: &Path) {
        self.entries.remove(path);
    }

    pub fn content(&self, path: &Path) -> Option<&[u8]> {
        self.entries.get(path).map(|entry| entry.content.as_slice())
    }

    fn tick(&mut self, content: &[u8]) -> FileStamp {
        self.clock += 1;
        FileStamp {
            modified: self.clock,
            len: content.len() as u64,
        }
    }

    fn check(&self, path: &Path) -> Result<(), StoreError> {
        if self.denied.iter().any(|denied| denied == path) {
            return Err(StoreError::PermissionDenied);
        }
        Ok(())
    }
}

impl DocumentStore for MemoryStore {
    fn read(&mut self, path: &Path) -> Result<Loaded, StoreError> {
        self.check(path)?;
        let entry = self.entries.get(path).ok_or(StoreError::NotFound)?;
        Ok(Loaded {
            content: entry.content.clone(),
            stamp: entry.stamp,
            read_only: entry.read_only,
        })
    }

    fn write(
        &mut self,
        path: &Path,
        content: &[u8],
        expectation: Expectation,
    ) -> Result<FileStamp, StoreError> {
        self.check(path)?;
        let current = self.entries.get(path);
        if current.is_some_and(|entry| entry.read_only) {
            return Err(StoreError::PermissionDenied);
        }
        let current_stamp = current.map(|entry| entry.stamp);
        let allowed = match expectation {
            Expectation::Unchanged(stamp) => current_stamp == Some(stamp),
            Expectation::Absent => current_stamp.is_none(),
            Expectation::Any => true,
        };
        if !allowed {
            return Err(StoreError::Conflict(current_stamp));
        }
        Ok(self.put(path, content))
    }

    fn stamp(&mut self, path: &Path) -> Result<Option<FileStamp>, StoreError> {
        self.check(path)?;
        Ok(self.entries.get(path).map(|entry| entry.stamp))
    }
}

impl crate::error::ErrorCode for StoreError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotFound => "store.not-found",
            Self::PermissionDenied => "store.permission-denied",
            Self::InvalidData => "store.invalid-data",
            Self::Conflict(_) => "store.conflict",
            Self::Other => "store.other",
        }
    }
}
