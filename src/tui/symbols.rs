//! Símbolos na paleta pelo servidor de linguagem (N.4).
//!
//! `@` lista os símbolos do documento ativo (`textDocument/documentSymbol`) e
//! `#` os do projeto (`workspace/symbol`, pedido de novo a cada mudança da
//! consulta). Enter vai ao símbolo; Alt+B volta.

use super::Viewer;
use crate::lsp::{Answer, Query, Symbol};
use rte_core::app::DocumentId;
use rte_core::ui::{PaletteAction, PaletteItem, PaletteKind, fuzzy_score};

/// O que a lista de símbolos atende.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SymbolKey {
    Local { document: DocumentId, revision: u64 },
    Project { document: DocumentId, query: String },
}

/// Símbolos pedidos para a paleta.
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolList {
    key: Option<SymbolKey>,
    /// Pedido em andamento.
    ticket: Option<u64>,
    pub symbols: Vec<Symbol>,
    /// Por que não há símbolos (sem servidor, servidor recusou…).
    pub status: Option<String>,
}

impl Viewer {
    /// Com a paleta em `@` ou `#`, pede os símbolos se a consulta mudou.
    pub(super) fn sync_palette_symbols(&mut self) {
        let Some(palette) = self.interface.palette() else {
            // Uma recusa não fica guardada: reabrir a paleta pede de novo.
            if self.symbols.status.is_some() {
                self.symbols.key = None;
            }
            return;
        };
        let kind = palette.kind();
        let query = palette
            .query()
            .get(1..)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let Some(document) = self.app.state.active() else {
            return;
        };
        let key = match kind {
            PaletteKind::LocalSymbols => SymbolKey::Local {
                document,
                revision: self
                    .texts
                    .get(document)
                    .map_or(0, |content| content.editor.buffer().revision()),
            },
            PaletteKind::ProjectSymbols => SymbolKey::Project { document, query },
            _ => return,
        };
        if self.symbols.key.as_ref() == Some(&key) {
            return;
        }
        let local = matches!(key, SymbolKey::Local { .. });
        // A consulta do projeto só muda o filtro do servidor: a lista antiga
        // fica à vista até a nova chegar.
        if local || !matches!(self.symbols.key, Some(SymbolKey::Project { .. })) {
            self.symbols.symbols.clear();
        }
        self.symbols.status = None;
        let text = match &key {
            SymbolKey::Project { query, .. } => query.clone(),
            SymbolKey::Local { .. } => String::new(),
        };
        self.symbols.key = Some(key);
        let query = if local {
            Query::DocumentSymbols
        } else {
            Query::WorkspaceSymbols
        };
        let before = self.message.take();
        self.symbols.ticket = self.send_query_text(query, false, &text);
        // A recusa vai para a paleta, não para a barra de avisos.
        if self.symbols.ticket.is_none() {
            self.symbols.status = self.message.take();
            // Sem pedido (servidor ainda iniciando, por exemplo): tenta de novo
            // na próxima atualização.
            self.symbols.key = None;
        }
        self.message = before;
        self.palette_cache.replace(None);
    }

    pub(super) fn symbols_answer(&mut self, answer: Answer) {
        let Answer::Symbols {
            ticket, symbols, ..
        } = answer
        else {
            return;
        };
        if self.symbols.ticket != Some(ticket) {
            return;
        }
        self.symbols.ticket = None;
        self.symbols.symbols = symbols;
        self.palette_cache.replace(None);
    }

    pub(super) fn symbols_failed(&mut self, ticket: u64) {
        if self.symbols.ticket == Some(ticket) {
            self.symbols.ticket = None;
            self.symbols.status = Some("O servidor não informou os símbolos.".into());
            self.palette_cache.replace(None);
        }
    }

    /// Itens da paleta para `@` e `#`, filtrados pela consulta.
    pub(super) fn symbol_items(&self, query: &str) -> Vec<PaletteItem> {
        let root = self.root.as_deref();
        let mut scored: Vec<(i32, usize, PaletteItem)> = self
            .symbols
            .symbols
            .iter()
            .enumerate()
            .filter_map(|(index, symbol)| {
                let score = fuzzy_score(query, &symbol.name)?;
                let path = root
                    .and_then(|root| symbol.target.path.strip_prefix(root).ok())
                    .unwrap_or(&symbol.target.path);
                let detail = [
                    symbol.kind.map(str::to_owned),
                    symbol.container.clone(),
                    Some(format!(
                        "{}:{}",
                        path.display(),
                        symbol.target.start.line + 1
                    )),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
                Some((
                    score,
                    index,
                    PaletteItem {
                        label: symbol.name.clone(),
                        detail,
                        action: PaletteAction::Symbol(index),
                    },
                ))
            })
            .collect();
        // Mesma pontuação: a ordem do servidor (a do arquivo, em `@`).
        scored.sort_by_key(|(score, index, _)| (std::cmp::Reverse(*score), *index));
        scored.into_iter().map(|(_, _, item)| item).collect()
    }

    /// Texto da paleta sem resultados de símbolos.
    pub(crate) fn symbols_empty_text(&self) -> String {
        if self.symbols.ticket.is_some() {
            "Buscando símbolos…".into()
        } else if let Some(status) = &self.symbols.status {
            status.clone()
        } else {
            "Nenhum resultado.".into()
        }
    }

    /// Enter num símbolo.
    pub(super) fn go_to_symbol(&mut self, index: usize) {
        if let Some(symbol) = self.symbols.symbols.get(index) {
            let target = symbol.target.clone();
            self.go_to_target(std::slice::from_ref(&target));
        }
    }
}
