//! Busca no arquivo (Frente L, L.1).
//!
//! Ctrl+F abre uma barra na parte de baixo do texto. A busca é incremental:
//! cada letra procura de novo a partir de onde a busca começou. Enter e F3
//! vão ao próximo resultado, Shift+Enter e Shift+F3 ao anterior, Alt+C liga
//! maiúsculas e minúsculas, Alt+W palavra inteira, e Esc fecha a barra
//! mantendo a seleção. Com a barra fechada, F3 e Shift+F3 repetem a última
//! busca.
//!
//! A contagem ("3 de 12") percorre o texto inteiro com prazo por desenho e por
//! tique, como o realce: num arquivo grande ela aparece como "12+" até
//! terminar. O destaque das ocorrências visíveis procura só nas linhas da
//! tela.

use super::Viewer;
use rats_input::{Chord, Key};
use rte_core::app::DocumentId;
use rte_text::{Direction, SearchOptions, Selection, line_ending, search};
use std::{
    ops::Range,
    time::{Duration, Instant},
};

/// Prazo da contagem em cada desenho e em cada tique.
pub(crate) const COUNT_DRAW_BUDGET: Duration = Duration::from_millis(10);
pub(crate) const COUNT_TICK_BUDGET: Duration = Duration::from_millis(100);

/// Para de contar depois deste número de resultados.
pub(crate) const COUNT_LIMIT: usize = 100_000;

/// Tamanho de cada pedaço da contagem: o prazo é conferido entre pedaços,
/// mesmo quando não há resultado.
const COUNT_CHUNK: usize = 256 * 1024;

/// Barra de busca aberta.
#[derive(Debug, Clone)]
pub(crate) struct FindBar {
    pub(crate) query: String,
    pub(crate) options: SearchOptions,
    /// Documento e seleção de onde a busca incremental parte.
    origin: Option<(DocumentId, Selection)>,
    /// Contagem dos resultados no texto inteiro.
    pub(crate) count: std::cell::RefCell<Option<Count>>,
}

/// Resultados contados para uma consulta numa revisão do texto.
#[derive(Debug, Clone)]
pub(crate) struct Count {
    key: (DocumentId, u64, String, SearchOptions),
    pub(crate) matches: Vec<Range<usize>>,
    /// Onde a contagem continua; `None` quando terminou.
    next: Option<usize>,
    /// Cópia do texto enquanto a contagem não termina, para não copiar o
    /// documento a cada desenho.
    text: Option<std::rc::Rc<str>>,
}

impl Count {
    pub(crate) fn complete(&self) -> bool {
        self.next.is_none()
    }
}

/// Última busca, lembrada depois de fechar a barra (F3 a repete).
#[derive(Debug, Clone, Default)]
pub(crate) struct LastSearch {
    pub(crate) query: String,
    pub(crate) options: SearchOptions,
}

/// Texto da consulta: só a primeira linha, sem caracteres de controle.
fn clean(text: &str) -> String {
    text.split(['\r', '\n'])
        .next()
        .unwrap_or_default()
        .chars()
        .filter(|ch| !ch.is_control())
        .collect()
}

impl Viewer {
    /// Abre a barra de busca (Ctrl+F). A seleção de uma linha vira a consulta;
    /// sem ela, volta a última busca.
    pub(super) fn open_find(&mut self) {
        let Some(id) = self.app.state.active() else {
            self.message = Some("Nenhum documento aberto para buscar.".into());
            return;
        };
        let Some(text) = self.texts.get(id) else {
            self.message = Some("O documento ainda não foi carregado.".into());
            return;
        };
        let selection = text.editor.selection();
        let selected = text.editor.selected_text();
        let query = if !selected.is_empty() && !selected.contains(['\n', '\r']) {
            clean(&selected)
        } else if let Some(bar) = &self.find {
            bar.query.clone()
        } else {
            self.last_search.query.clone()
        };
        let options = self
            .find
            .as_ref()
            .map_or(self.last_search.options, |bar| bar.options);
        self.interface.focus_editor();
        self.find = Some(FindBar {
            query,
            options,
            origin: Some((id, selection)),
            count: Default::default(),
        });
    }

    /// A barra recebe teclas e texto: está aberta e o foco está no texto
    /// (com o explorador em foco, as teclas vão para ele).
    pub(super) fn find_active(&self) -> bool {
        self.find.is_some() && !self.explorer_focused()
    }

    /// Fecha a barra e mantém a seleção.
    pub(super) fn close_find(&mut self) {
        if let Some(bar) = self.find.take() {
            self.last_search = LastSearch {
                query: bar.query,
                options: bar.options,
            };
        }
    }

    /// Tecla com a barra aberta. Devolve `false` para as teclas que seguem
    /// para o mapa normal (movimentos, salvar, paleta...).
    pub(super) fn find_key(&mut self, chord: Chord, repeat: bool) -> bool {
        let m = chord.modifiers;
        // Tecla segurada repete só apagar e andar pelos resultados; os
        // atalhos da barra valem no toque.
        if repeat && !matches!(chord.key, Key::Backspace | Key::Enter | Key::Function(3)) {
            let bar_shortcut = match chord.key {
                Key::Escape | Key::Delete | Key::Tab => !m.control && !m.alt,
                Key::Char('c' | 'w') => m.alt && !m.control,
                Key::Char('f') => m.control && !m.alt,
                _ => false,
            };
            return bar_shortcut;
        }
        match chord.key {
            Key::Escape if !m.control && !m.alt => {
                self.swallow_repeat = true;
                self.close_find();
            }
            Key::Enter | Key::Function(3) if !m.control && !m.alt => {
                let direction = if m.shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                };
                self.find_step(direction);
            }
            Key::Backspace if !m.control && !m.alt => {
                if let Some(bar) = self.find.as_mut() {
                    bar.query.pop();
                }
                self.find_incremental();
            }
            Key::Char('c') if m.alt && !m.control => {
                if let Some(bar) = self.find.as_mut() {
                    bar.options.case_sensitive = !bar.options.case_sensitive;
                }
                self.find_incremental();
            }
            Key::Char('w') if m.alt && !m.control => {
                if let Some(bar) = self.find.as_mut() {
                    bar.options.whole_word = !bar.options.whole_word;
                }
                self.find_incremental();
            }
            // Ctrl+F com a barra aberta pega a seleção atual de novo.
            Key::Char('f') if m.control && !m.alt => self.open_find(),
            // Teclas que editariam o documento ficam na barra.
            Key::Delete | Key::Tab if !m.control && !m.alt => {}
            _ => return false,
        }
        true
    }

    /// Texto digitado ou colado na barra.
    pub(super) fn find_text(&mut self, text: &str) {
        let text = clean(text);
        if text.is_empty() {
            return;
        }
        if let Some(bar) = self.find.as_mut() {
            bar.query.push_str(&text);
        }
        self.find_incremental();
    }

    /// Ponto de partida da busca no documento ativo. Trocar de documento com a
    /// barra aberta recomeça da seleção dele.
    fn find_origin(&mut self, id: DocumentId) -> Option<Selection> {
        let current = self.texts.get(id)?.editor.selection();
        let bar = self.find.as_mut()?;
        match bar.origin {
            Some((document, selection)) if document == id => Some(selection),
            _ => {
                bar.origin = Some((id, current));
                Some(current)
            }
        }
    }

    /// Procura de novo a partir do início da busca, a cada mudança na consulta
    /// ou nas opções. Sem resultado, a seleção volta ao ponto de partida.
    fn find_incremental(&mut self) {
        self.message = None;
        let Some(id) = self.app.state.active() else {
            return;
        };
        let Some(origin) = self.find_origin(id) else {
            return;
        };
        let Some(bar) = self.find.as_ref() else {
            return;
        };
        let (query, options) = (bar.query.clone(), bar.options);
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            if query.is_empty() {
                editor.set_selection(origin);
                return;
            }
            editor.set_selection(Selection::cursor(origin.range().start));
            if editor.find(&query, options, Direction::Forward).is_none() {
                editor.set_selection(origin);
            }
        });
        self.follow_cursor(id);
    }

    /// Próximo ou anterior resultado (Enter, F3 e Shift com eles). Com a barra
    /// fechada, repete a última busca.
    pub(super) fn find_step(&mut self, direction: Direction) {
        self.message = None;
        let Some(id) = self.app.state.active() else {
            return;
        };
        let (query, options) = match &self.find {
            Some(bar) => (bar.query.clone(), bar.options),
            None => (self.last_search.query.clone(), self.last_search.options),
        };
        if query.is_empty() {
            if self.find.is_none() {
                self.open_find();
            }
            return;
        }
        let found = self
            .texts
            .edit(&mut self.app.state, id, |editor| {
                editor.find(&query, options, direction).is_some()
            })
            .unwrap_or(false);
        if found {
            let selection = self.texts.get(id).map(|text| text.editor.selection());
            if let (Some(bar), Some(selection)) = (self.find.as_mut(), selection) {
                bar.origin = Some((id, selection));
            }
            self.follow_cursor(id);
        } else if self.find.is_none() {
            self.message = Some(format!("Nenhum resultado para “{query}”."));
        }
    }

    /// Continua a contagem no tique. Devolve `true` se ela avançou.
    pub(super) fn catch_up_find(&self) -> bool {
        let Some(id) = self.app.state.active() else {
            return false;
        };
        let pending = self
            .find
            .as_ref()
            .and_then(|bar| bar.count.borrow().as_ref().map(|count| !count.complete()))
            .unwrap_or(false);
        pending && {
            self.find_count(id, COUNT_TICK_BUDGET);
            true
        }
    }

    /// Resultados contados até agora no documento `id`, continuando a
    /// contagem por até `budget`.
    pub(crate) fn find_count(&self, id: DocumentId, budget: Duration) -> Option<Count> {
        let bar = self.find.as_ref()?;
        let editor = &self.texts.get(id)?.editor;
        let query = line_ending::normalize(&bar.query).into_owned();
        if query.is_empty() {
            return None;
        }
        let key = (id, editor.buffer().revision(), query, bar.options);
        let mut slot = bar.count.borrow_mut();
        if slot.as_ref().is_none_or(|count| count.key != key) {
            *slot = Some(Count {
                key: key.clone(),
                matches: Vec::new(),
                next: Some(0),
                text: None,
            });
        }
        let count = slot.as_mut()?;
        if let Some(mut from) = count.next {
            let text = count
                .text
                .get_or_insert_with(|| editor.text().into())
                .clone();
            let deadline = Instant::now() + budget;
            count.next = loop {
                if from > text.len() {
                    break None;
                }
                let mut end = (from + COUNT_CHUNK).min(text.len() + 1);
                while end <= text.len() && !text.is_char_boundary(end) {
                    end += 1;
                }
                match search::find_between(&text, &key.2, from..end, key.3) {
                    Some(found) => {
                        // Resultado vazio não acontece (consulta não vazia),
                        // mas avançar ao menos um byte evita laço infinito.
                        from = found.end.max(found.start + 1);
                        count.matches.push(found);
                        if count.matches.len() >= COUNT_LIMIT {
                            break None;
                        }
                        if count.matches.len() % 64 != 0 {
                            continue;
                        }
                    }
                    None => from = end,
                }
                if Instant::now() >= deadline {
                    break Some(from);
                }
            };
            if count.next.is_none() {
                count.text = None;
            }
        }
        let mut result = count.clone();
        result.text = None;
        Some(result)
    }
}

/// Resultados de `query` dentro de `range` do texto, para destacar as linhas
/// visíveis. `slice` é o texto de `range`.
pub(crate) fn visible_matches(
    slice: &str,
    offset: usize,
    query: &str,
    options: SearchOptions,
) -> Vec<Range<usize>> {
    let query = line_ending::normalize(query);
    search::find_all(slice, &query, options)
        .into_iter()
        .map(|found| found.start + offset..found.end + offset)
        .collect()
}
