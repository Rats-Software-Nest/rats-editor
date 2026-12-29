//! Diagnósticos do servidor de linguagem na TUI (N.1).
//!
//! Os trechos aparecem sublinhados (erros e avisos também na cor da
//! gravidade), a barra de status conta erros e avisos do documento ativo, a
//! barra de avisos mostra o diagnóstico sob o cursor, e F8/Shift+F8 andam
//! entre eles.

use super::Viewer;
use crate::lsp::diagnostics::{Diagnostic, Severity};
use rte_text::{Direction, Selection};
use std::ops::Range;

impl Viewer {
    /// Diagnósticos do documento ativo, sem as dicas, com os bytes no texto
    /// atual, em ordem.
    pub(crate) fn active_diagnostics(&self) -> Vec<(Range<usize>, &Diagnostic)> {
        let Some(document) = self.app.state.active_document() else {
            return Vec::new();
        };
        let (Some(path), Some(content)) = (document.path(), self.texts.get(document.id())) else {
            return Vec::new();
        };
        let Some(published) = self.lsp.diagnostics(path) else {
            return Vec::new();
        };
        let buffer = content.editor.buffer();
        // Dicas (como "esperado por causa disto") não são sublinhadas nem
        // visitadas por F8: elas acompanham outro diagnóstico.
        published
            .items
            .iter()
            .filter(|item| item.severity != Severity::Hint)
            .map(|item| (item.bytes(buffer, published.encoding), item))
            .collect()
    }

    /// "✖ 2 ⚠ 1" para a barra de status, sem nada quando não há erros nem
    /// avisos.
    pub(crate) fn diagnostic_counts(&self) -> Option<String> {
        let diagnostics = self.active_diagnostics();
        let count = |severity| {
            diagnostics
                .iter()
                .filter(|(_, item)| item.severity == severity)
                .count()
        };
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        (errors + warnings > 0).then(|| format!("✖ {errors} ⚠ {warnings}"))
    }

    /// Diagnóstico mais grave sob o cursor.
    pub(crate) fn diagnostic_at_cursor(&self) -> Option<(Severity, String)> {
        // A seleção de F8 termina depois do trecho: vale o começo dela.
        let at = self
            .app
            .state
            .active()
            .and_then(|id| self.texts.get(id))?
            .editor
            .selection()
            .range()
            .start;
        self.active_diagnostics()
            .into_iter()
            .filter(|(range, _)| range.contains(&at) || range.start == at)
            .min_by_key(|(_, item)| item.severity)
            .map(|(_, item)| (item.severity, item.summary()))
    }

    /// F8 e Shift+F8: seleciona o próximo ou o anterior, dando a volta.
    pub(super) fn diagnostic_step(&mut self, direction: Direction) {
        let Some(id) = self.app.state.active() else {
            return;
        };
        let ranges: Vec<Range<usize>> = self
            .active_diagnostics()
            .into_iter()
            .map(|(range, _)| range)
            .collect();
        if ranges.is_empty() {
            self.message = Some("Nenhum diagnóstico neste documento.".into());
            return;
        }
        let Some(selection) = self.texts.get(id).map(|content| content.editor.selection()) else {
            return;
        };
        let at = selection.range().start;
        let target = match direction {
            Direction::Forward => ranges
                .iter()
                .find(|range| range.start > at)
                .or_else(|| ranges.first()),
            Direction::Backward => ranges
                .iter()
                .rev()
                .find(|range| range.start < at)
                .or_else(|| ranges.last()),
        }
        .cloned();
        if let Some(range) = target {
            let _ = self.texts.edit(&mut self.app.state, id, |editor| {
                editor.set_selection(Selection::new(range.start, range.end));
            });
            self.follow_cursor(id);
        }
    }
}
