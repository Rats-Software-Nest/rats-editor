//! Painel de busca no projeto (Frente L, L.3).
//!
//! Ctrl+Shift+F (ou Alt+F, nos terminais que não distinguem Ctrl+Shift+F de
//! Ctrl+F) mostra o painel Busca na região lateral e põe o foco no campo da
//! consulta. Enter começa a busca numa thread
//! ([`crate::platform::project_search`]); os resultados chegam aos poucos,
//! agrupados por arquivo. Setas e PgUp/PgDn andam pelas linhas, Enter (ou um
//! clique) abre o arquivo no resultado, Alt+C, Alt+W e Alt+R mudam as opções e
//! buscam de novo, e Esc cancela a busca em andamento e volta ao texto.
//!
//! Substituir no projeto (L.4): Ctrl+H mostra o campo "Substituir" e Tab
//! troca de campo. Alt+X tira (ou devolve) o arquivo da linha selecionada, e
//! Alt+A, ou Enter no campo "Substituir", pede confirmação num diálogo. Só
//! vale para os resultados da busca atual, completa e sem limite. Arquivos
//! fechados são gravados pelo [`crate::platform::project_replace`], que
//! recusa os que mudaram depois da busca; documentos abertos recebem a troca
//! no texto, com desfazer, e não são salvos.

use super::Viewer;
use super::dialog::{DialogState, Modal};
use crate::platform::{
    project_replace::{self, Skipped},
    project_search::{self, FileMatches, SearchEvent, SearchHandle, SearchLimits, Summary},
};
use rats_input::{Chord, Key};
use rte_core::{
    security::AccessDecision,
    ui::{Focus, PanelId},
};
use rte_text::{Pattern, SearchOptions, Selection};
use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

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
    /// Texto da substituição, com o campo visível (L.4).
    pub(crate) replace: Option<String>,
    /// Campo que recebe a digitação.
    pub(crate) field: Field,
    /// Arquivos (índices em `results`) tirados da substituição.
    pub(crate) excluded: BTreeSet<usize>,
}

/// Campo do painel que recebe a digitação.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Field {
    #[default]
    Query,
    Replace,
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

    /// Campo em edição.
    fn field_mut(&mut self) -> &mut String {
        match (self.field, &mut self.replace) {
            (Field::Replace, Some(replace)) => replace,
            _ => &mut self.query,
        }
    }

    /// Arquivo da linha selecionada.
    fn selected_file(&self) -> Option<usize> {
        self.rows().get(self.selected).map(|row| match *row {
            Row::File(file) | Row::Line(file, _) => file,
        })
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
        search.excluded.clear();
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
                search.field_mut().pop();
            }
            Key::Char('h') if m.control && !m.alt && !m.shift && !repeat => {
                if search.replace.take().is_none() {
                    search.replace = Some(String::new());
                    search.field = Field::Replace;
                } else {
                    search.field = Field::Query;
                }
            }
            Key::Tab if plain && !m.shift && search.replace.is_some() => {
                search.field = match search.field {
                    Field::Query => Field::Replace,
                    Field::Replace => Field::Query,
                };
            }
            Key::Char('x') if m.alt && !m.control && !repeat => {
                if search.replace.is_some()
                    && let Some(file) = search.selected_file()
                    && !search.excluded.remove(&file)
                {
                    search.excluded.insert(file);
                }
            }
            Key::Char('a') if m.alt && !m.control && !repeat => self.ask_project_replace(),
            Key::Enter if plain && !repeat && search.field == Field::Replace => {
                self.ask_project_replace();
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
            Key::Enter | Key::Escape | Key::Char('c' | 'w' | 'r' | 'h' | 'x' | 'a') if repeat => {}
            _ => return false,
        }
        true
    }

    /// Texto digitado ou colado na consulta.
    pub(super) fn search_text(&mut self, text: &str) {
        let line = text.split(['\r', '\n']).next().unwrap_or_default();
        self.project_search
            .field_mut()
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

    /// Alt+A: confere se dá para substituir e pede confirmação.
    fn ask_project_replace(&mut self) {
        let search = &self.project_search;
        let problem = if search.replace.is_none() {
            Some("Ctrl+H mostra o campo de substituição.")
        } else if search.running.is_some() {
            Some("Espere a busca terminar para substituir.")
        } else if search.searched.as_ref() != Some(&search.key()) {
            Some("A consulta mudou: tecle Enter no campo da busca antes de substituir.")
        } else if search
            .summary
            .is_some_and(|summary| summary.cancelled || summary.truncated.is_some())
        {
            Some("A busca não chegou ao fim (limite ou cancelada): refine a consulta.")
        } else {
            None
        };
        if let Some(problem) = problem {
            self.message = Some(problem.into());
            return;
        }
        let included: Vec<&FileMatches> = search
            .results
            .iter()
            .enumerate()
            .filter(|(file, _)| !search.excluded.contains(file))
            .map(|(_, matches)| matches)
            .collect();
        if included.is_empty() {
            self.message = Some("Nenhum arquivo marcado para substituir.".into());
            return;
        }
        let lines = included.iter().map(|matches| matches.lines.len()).sum();
        let files = included.len();
        self.dialog = Some(DialogState {
            kind: Modal::ProjectReplace { lines, files },
            selected: 1,
        });
    }

    /// Documento aberto do arquivo `path`, mesmo que aberto por outro
    /// caminho (um link para a pasta, por exemplo).
    fn open_document_at(&self, path: &std::path::Path) -> Option<rte_core::app::DocumentId> {
        if let Some(id) = self.app.state.find_path(path) {
            return Some(id);
        }
        let real = std::fs::canonicalize(path).ok()?;
        self.app.state.documents().iter().find_map(|document| {
            let other = document.path()?;
            (std::fs::canonicalize(other).ok()? == real).then(|| document.id())
        })
    }

    /// Substitui nos arquivos marcados (depois da confirmação) e busca de
    /// novo.
    pub(super) fn replace_in_project(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let search = &self.project_search;
        let Some(replacement) = search.replace.clone() else {
            return;
        };
        let pattern = match Pattern::new(&search.query, search.options, search.regex) {
            Ok(pattern) => pattern,
            Err(error) => {
                self.message = Some(error.to_string());
                return;
            }
        };
        let files: Vec<_> = search
            .results
            .iter()
            .enumerate()
            .filter(|(file, _)| !search.excluded.contains(file))
            .map(|(_, matches)| (root.join(&matches.path), matches.stamp))
            .collect();
        let mut report = Report::default();
        for (path, stamp) in files {
            if let Some(id) = self.open_document_at(&path) {
                let result = self.texts.edit(&mut self.app.state, id, |editor| {
                    editor.replace_all_pattern(&pattern, &replacement)
                });
                match result {
                    Ok(0) => {}
                    Ok(count) => {
                        report.replaced += count;
                        report.open += 1;
                    }
                    // Somente leitura ou ainda carregando.
                    Err(_) => report.skipped_open += 1,
                }
                continue;
            }
            // A mesma política do salvar: nenhum link (em qualquer parte do
            // caminho) leva a gravação para fora do projeto.
            let allowed = crate::platform::access::resolved_target(&path).is_ok_and(|resolved| {
                self.access.check_save(&path, &resolved) == AccessDecision::Allow
            });
            if !allowed {
                report.failed += 1;
                continue;
            }
            match project_replace::replace_in_file(
                &mut self.store,
                &path,
                stamp,
                &pattern,
                &replacement,
            ) {
                Ok(0) => {}
                Ok(count) => {
                    report.replaced += count;
                    report.saved += 1;
                }
                Err(Skipped::Changed) => report.changed += 1,
                Err(Skipped::ReadOnly | Skipped::NotText | Skipped::Failed) => report.failed += 1,
            }
        }
        self.message = Some(report.describe());
        self.run_project_search();
    }
}

/// Resultado de uma substituição no projeto.
#[derive(Debug, Default)]
struct Report {
    replaced: usize,
    saved: usize,
    open: usize,
    changed: usize,
    failed: usize,
    skipped_open: usize,
}

impl Report {
    fn describe(&self) -> String {
        let plural =
            |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut text = format!(
            "{} trocadas: {} gravados",
            plural(self.replaced, "ocorrência", "ocorrências"),
            plural(self.saved, "arquivo", "arquivos"),
        );
        if self.open > 0 {
            text.push_str(&format!(
                ", {} sem salvar",
                plural(self.open, "aberto", "abertos")
            ));
        }
        text.push('.');
        if self.changed > 0 {
            text.push_str(&if self.changed == 1 {
                " 1 arquivo mudou depois da busca e ficou de fora.".to_owned()
            } else {
                format!(
                    " {} arquivos mudaram depois da busca e ficaram de fora.",
                    self.changed
                )
            });
        }
        let failed = self.failed + self.skipped_open;
        if failed > 0 {
            text.push_str(&if failed == 1 {
                " 1 arquivo não pôde ser alterado.".to_owned()
            } else {
                format!(" {failed} arquivos não puderam ser alterados.")
            });
        }
        text
    }
}
