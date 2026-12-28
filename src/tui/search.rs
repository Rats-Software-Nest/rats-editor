//! Painel de busca no projeto (Frente L, L.3).
//!
//! Ctrl+Shift+F (ou Alt+F, nos terminais que não distinguem Ctrl+Shift+F de
//! Ctrl+F) mostra o painel Busca na região lateral e põe o foco no campo da
//! consulta. Enter começa a busca numa thread
//! ([`crate::platform::project_search`]); os resultados chegam aos poucos,
//! agrupados por arquivo. Setas e PgUp/PgDn andam pelas linhas, Enter (ou um
//! clique) abre o arquivo no resultado, Alt+C, Alt+W e Alt+R mudam as opções e
//! buscam de novo, e Esc cancela a busca em andamento e volta ao texto.

use super::Viewer;
use crate::platform::project_search::{
    self, FileMatches, SearchEvent, SearchHandle, SearchLimits, Summary,
};
use rats_input::{Chord, Key};
use rte_core::ui::{Focus, PanelId};
use rte_text::{Pattern, SearchOptions, Selection};
use std::{path::PathBuf, sync::Arc};

/// Estado do painel.
#[derive(Debug, Default)]
pub(crate) struct ProjectSearch {
    pub(crate) query: String,
    pub(crate) options: SearchOptions,
    pub(crate) regex: bool,
    /// Consulta e opções dos resultados mostrados.
    pub(crate) searched: Option<(String, SearchOptions, bool)>,
    pub(crate) results: Vec<FileMatches>,
    pub(crate) summary: Option<Summary>,
    pub(crate) running: Option<SearchHandle>,
    pub(crate) error: Option<String>,
    /// Linha selecionada na lista (cabeçalhos de arquivo e resultados).
    pub(crate) selected: usize,
}

/// Linha da lista de resultados.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Row {
    /// Cabeçalho do arquivo `file`.
    File(usize),
    /// Resultado `line` do arquivo `file`.
    Line(usize, usize),
}

impl ProjectSearch {
    /// Linhas da lista, na ordem em que aparecem.
    pub(crate) fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        for (file, matches) in self.results.iter().enumerate() {
            rows.push(Row::File(file));
            rows.extend((0..matches.lines.len()).map(|line| Row::Line(file, line)));
        }
        rows
    }

    /// Linhas com resultado e arquivos encontrados até agora.
    pub(crate) fn totals(&self) -> (usize, usize) {
        let lines = self.results.iter().map(|file| file.lines.len()).sum();
        (lines, self.results.len())
    }

    fn key(&self) -> (String, SearchOptions, bool) {
        (self.query.clone(), self.options, self.regex)
    }

    /// Recebe os resultados que chegaram. Devolve `true` se algo mudou.
    pub(crate) fn poll(&mut self) -> bool {
        let Some(handle) = &self.running else {
            return false;
        };
        let events = handle.drain();
        let changed = !events.is_empty();
        for event in events {
            match event {
                SearchEvent::File(file) => self.results.push(file),
                SearchEvent::Done(summary) => {
                    self.summary = Some(summary);
                    self.running = None;
                }
            }
        }
        changed
    }
}

impl Viewer {
    /// O painel Busca tem o foco.
    pub(super) fn search_focused(&self) -> bool {
        matches!(
            self.interface.focus(&self.app.state),
            Focus::Panel(PanelId::Search)
        )
    }

    /// Mostra o painel Busca e põe o foco nele. A seleção de uma linha vira a
    /// consulta.
    pub(super) fn open_project_search(&mut self) {
        if self.root.is_none() {
            self.message = Some("Sem workspace: abra uma pasta ou um arquivo de projeto.".into());
            return;
        }
        if !self.explorer_fits() {
            self.message = Some("O terminal está estreito demais para o painel de busca.".into());
            return;
        }
        let state = &mut self.app.state;
        let shown = self
            .interface
            .show_panel(PanelId::Search, state)
            .and_then(|()| self.interface.focus_panel(PanelId::Search, state));
        if let Err(error) = shown {
            self.message = Some(error.to_string());
            return;
        }
        let selected = self
            .app
            .state
            .active()
            .and_then(|id| self.texts.get(id))
            .map(|text| text.editor.selected_text())
            .filter(|text| !text.is_empty() && !text.contains(['\n', '\r']));
        if let Some(text) = selected {
            let search = &mut self.project_search;
            search.query = if search.regex {
                Pattern::escape(&text)
            } else {
                text
            };
        }
    }

    /// Começa (ou recomeça) a busca com a consulta e as opções atuais.
    fn run_project_search(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let search = &mut self.project_search;
        // Soltar a busca anterior a cancela.
        search.running = None;
        search.results.clear();
        search.summary = None;
        search.selected = 0;
        search.error = None;
        search.searched = None;
        if search.query.is_empty() {
            return;
        }
        match Pattern::new(&search.query, search.options, search.regex) {
            Ok(pattern) => {
                search.searched = Some(search.key());
                search.running = Some(project_search::start(
                    root,
                    Arc::new(pattern),
                    SearchLimits::default(),
                ));
            }
            Err(error) => search.error = Some(error.to_string()),
        }
    }

    /// Tecla com o painel em foco. Devolve `false` para as que seguem para o
    /// mapa normal (salvar, sair, trocar de documento, paleta...).
    pub(super) fn search_key(&mut self, chord: Chord, repeat: bool) -> bool {
        let m = chord.modifiers;
        let plain = !m.control && !m.alt;
        let count = self.project_search.rows().len();
        let page = self.viewport.get().0.max(1);
        let search = &mut self.project_search;
        let moved = |selected: usize, delta: isize| -> usize {
            if count == 0 {
                0
            } else {
                selected.saturating_add_signed(delta).min(count - 1)
            }
        };
        match chord.key {
            Key::Escape if plain && !repeat => {
                self.swallow_repeat = true;
                if let Some(handle) = &search.running {
                    handle.cancel();
                }
                self.interface.focus_editor();
            }
            Key::Up if plain => search.selected = moved(search.selected, -1),
            Key::Down if plain => search.selected = moved(search.selected, 1),
            Key::PageUp if plain => search.selected = moved(search.selected, -(page as isize)),
            Key::PageDown if plain => search.selected = moved(search.selected, page as isize),
            Key::Home if m.control => search.selected = 0,
            Key::End if m.control => search.selected = count.saturating_sub(1),
            Key::Backspace if plain => {
                search.query.pop();
            }
            Key::Enter if plain && !repeat => {
                if search.searched.as_ref() == Some(&search.key()) && count > 0 {
                    let selected = search.selected;
                    self.open_search_row(selected);
                } else {
                    self.run_project_search();
                }
            }
            Key::Char('c') if m.alt && !m.control && !repeat => {
                search.options.case_sensitive = !search.options.case_sensitive;
                self.run_project_search();
            }
            Key::Char('w') if m.alt && !m.control && !repeat => {
                search.options.whole_word = !search.options.whole_word;
                self.run_project_search();
            }
            Key::Char('r') if m.alt && !m.control && !repeat => {
                search.regex = !search.regex;
                self.run_project_search();
            }
            // Teclas que editariam o documento não chegam a ele.
            Key::Delete | Key::Tab | Key::Left | Key::Right | Key::Home | Key::End if plain => {}
            Key::Enter | Key::Escape | Key::Char('c' | 'w' | 'r') if repeat => {}
            _ => return false,
        }
        true
    }

    /// Texto digitado ou colado na consulta.
    pub(super) fn search_text(&mut self, text: &str) {
        let line = text.split(['\r', '\n']).next().unwrap_or_default();
        self.project_search
            .query
            .extend(line.chars().filter(|ch| !ch.is_control()));
    }

    /// Abre o arquivo da linha `index` da lista, no resultado.
    pub(super) fn open_search_row(&mut self, index: usize) {
        let rows = self.project_search.rows();
        let Some(row) = rows.get(index).copied() else {
            return;
        };
        self.project_search.selected = index;
        let (file, line) = match row {
            Row::File(file) => (file, 0),
            Row::Line(file, line) => (file, line),
        };
        let Some(matches) = self.project_search.results.get(file) else {
            return;
        };
        let Some(found) = matches.lines.get(line) else {
            return;
        };
        let (line, range) = (
            found.line,
            found.ranges.first().cloned().unwrap_or_default(),
        );
        let Some(root) = &self.root else {
            return;
        };
        let path: PathBuf = root.join(&matches.path);
        let Some(id) = self.open_file(path) else {
            return;
        };
        if self.texts.get(id).is_none() {
            // Arquivo grande esperando confirmação, ou ainda carregando.
            self.message = Some(format!(
                "O arquivo ainda não foi carregado: depois, vá à linha {} com Ctrl+G.",
                line + 1
            ));
            return;
        }
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            let buffer = editor.buffer();
            if line >= buffer.len_lines() {
                return;
            }
            // O arquivo pode ter mudado desde a busca: a seleção fica dentro
            // da linha.
            let bounds = buffer.line_range(line);
            let start = (bounds.start + range.start).min(bounds.end);
            let end = (bounds.start + range.end).min(bounds.end);
            editor.set_selection(Selection::new(start, end));
        });
        self.follow_cursor(id);
    }

    /// Clique na linha `index` da lista (K.10).
    pub(super) fn click_search(&mut self, index: usize) {
        let state = &mut self.app.state;
        if self.interface.focus(state) != Focus::Panel(PanelId::Search)
            && self.interface.focus_panel(PanelId::Search, state).is_err()
        {
            return;
        }
        self.open_search_row(index);
    }
}
