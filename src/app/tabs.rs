//! Abas e ordenação dos documentos abertos (E.08 e E.09).

use super::{
    document::{DocumentState, ExternalChange, LoadState},
    ids::DocumentId,
    path,
    state::EditorState,
};
use crate::error::StateError;

/// Dados de uma aba para o frontend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub id: DocumentId,
    /// Nome do arquivo, com os diretórios necessários para distinguir homônimos.
    pub title: String,
    pub active: bool,
    pub pinned: bool,
    pub modified: bool,
    pub read_only: bool,
    pub load: LoadState,
    pub external: Option<ExternalChange>,
}

/// Critério de ordenação das abas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    /// Pelo título exibido, sem diferenciar maiúsculas.
    Name,
    /// Pelo caminho normalizado; documentos sem nome ficam no fim do grupo.
    Path,
    /// Pela ordem em que foram abertos.
    Opened,
}

impl EditorState {
    /// Abas na ordem atual: fixadas primeiro, depois as demais.
    pub fn tabs(&self) -> Vec<Tab> {
        let documents = self.documents();
        // Títulos a partir da chave normalizada, para não exibir `.` e `..`.
        let paths: Vec<_> = documents.iter().map(DocumentState::key).collect();
        let titles = path::tab_titles(&paths);
        documents
            .iter()
            .zip(titles)
            .map(|(document, title)| Tab {
                id: document.id(),
                title: title.unwrap_or_else(|| document.display_name()),
                active: self.active() == Some(document.id()),
                pinned: document.is_pinned(),
                modified: document.is_modified(),
                read_only: document.is_read_only(),
                load: document.load_state(),
                external: document.external_change(),
            })
            .collect()
    }

    /// Fixa um documento, levando-o ao fim do grupo de fixados.
    pub fn pin(&mut self, id: DocumentId) -> Result<(), StateError> {
        self.set_pinned(id, true)
    }

    /// Desafixa um documento, levando-o ao início do grupo não fixado.
    pub fn unpin(&mut self, id: DocumentId) -> Result<(), StateError> {
        self.set_pinned(id, false)
    }

    /// Move um documento para a posição indicada dentro do seu grupo.
    ///
    /// Fixados ficam sempre antes dos demais, então a posição é limitada ao
    /// intervalo do grupo do documento.
    pub fn move_document(&mut self, id: DocumentId, index: usize) -> Result<(), StateError> {
        self.ensure_open()?;
        let from = self.position(id)?;
        let pinned = self.documents()[from].is_pinned();
        let (start, end) = self.group_range(pinned);
        let documents = self.documents_mut();
        let document = documents.remove(from);
        let target = index.clamp(start, end - 1);
        documents.insert(target, document);
        Ok(())
    }

    /// Ordena as abas pelo critério, mantendo fixados e não fixados separados.
    pub fn sort_documents(&mut self, key: SortKey) -> Result<(), StateError> {
        self.ensure_open()?;
        let titles: Vec<(DocumentId, String)> = self
            .tabs()
            .into_iter()
            .map(|tab| (tab.id, tab.title.to_lowercase()))
            .collect();
        let title = |id: DocumentId| {
            titles
                .iter()
                .find(|(other, _)| *other == id)
                .map(|(_, title)| title.clone())
                .unwrap_or_default()
        };
        self.documents_mut().sort_by(|a, b| {
            let group = b.is_pinned().cmp(&a.is_pinned());
            let order = match key {
                SortKey::Name => title(a.id()).cmp(&title(b.id())),
                SortKey::Path => match (a.key(), b.key()) {
                    (Some(x), Some(y)) => x.cmp(y),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => a.id().cmp(&b.id()),
                },
                SortKey::Opened => a.id().cmp(&b.id()),
            };
            group.then(order)
        });
        Ok(())
    }

    fn set_pinned(&mut self, id: DocumentId, pinned: bool) -> Result<(), StateError> {
        self.ensure_open()?;
        let from = self.position(id)?;
        if self.documents()[from].is_pinned() == pinned {
            return Ok(());
        }
        let documents = self.documents_mut();
        let mut document = documents.remove(from);
        document.set_pinned(pinned);
        let boundary = documents.iter().filter(|d| d.is_pinned()).count();
        documents.insert(boundary, document);
        Ok(())
    }

    fn position(&self, id: DocumentId) -> Result<usize, StateError> {
        self.documents()
            .iter()
            .position(|document| document.id() == id)
            .ok_or(StateError::UnknownDocument(id))
    }

    /// Intervalo `[início, fim)` do grupo de fixados ou de não fixados.
    fn group_range(&self, pinned: bool) -> (usize, usize) {
        let boundary = self.documents().iter().filter(|d| d.is_pinned()).count();
        if pinned {
            (0, boundary)
        } else {
            (boundary, self.documents().len())
        }
    }
}
