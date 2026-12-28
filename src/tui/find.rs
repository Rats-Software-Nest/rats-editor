//! Busca e substituição no arquivo (Frente L, L.1 e L.2).
//!
//! Ctrl+F abre uma barra na parte de baixo do texto. A busca é incremental:
//! cada letra procura de novo a partir de onde a busca começou. Enter e F3
//! vão ao próximo resultado, Shift+Enter e Shift+F3 ao anterior, Alt+C liga
//! maiúsculas e minúsculas, Alt+W palavra inteira, Alt+R expressão regular, e
//! Esc fecha a barra mantendo a seleção. Com a barra fechada, F3 e Shift+F3
//! repetem a última busca.
//!
//! Ctrl+H abre a mesma barra com uma segunda linha, de substituição (L.2).
//! Tab alterna entre os campos; Enter no campo de substituição troca o
//! resultado selecionado e vai ao próximo, e Alt+A troca todos num passo de
//! desfazer. Na expressão regular, a substituição usa os grupos (`$1`,
//! `${nome}`, `$$` para um cifrão); o erro de sintaxe aparece na barra.
//! Documentos somente leitura só buscam.
//!
//! A contagem ("3 de 12") percorre o texto inteiro com prazo por desenho e por
//! tique, como o realce: num arquivo grande ela aparece como "12+" até
//! terminar. O destaque das ocorrências visíveis procura só nas linhas da
//! tela.

use super::Viewer;
use rats_input::{Chord, Key};
use rte_core::{
    app::{DocumentId, StateError},
    ui::Focus,
};
use rte_text::{Direction, Pattern, SearchOptions, Selection};
use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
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

/// Campo da barra que recebe a digitação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Field {
    Query,
    Replace,
}

/// Consulta, opções e se é expressão regular.
type PatternKey = (String, SearchOptions, bool);
type Compiled = Result<Rc<Pattern>, String>;

/// Barra de busca aberta.
#[derive(Debug, Clone)]
pub(crate) struct FindBar {
    pub(crate) query: String,
    pub(crate) options: SearchOptions,
    /// A consulta é uma expressão regular (Alt+R).
    pub(crate) regex: bool,
    /// Texto da substituição; `Some` com a linha de substituição aberta.
    pub(crate) replace: Option<String>,
    pub(crate) field: Field,
    /// Documento e seleção de onde a busca incremental parte.
    origin: Option<(DocumentId, Selection)>,
    /// Padrão compilado para a consulta atual.
    pattern: RefCell<Option<(PatternKey, Compiled)>>,
    /// Contagem dos resultados no texto inteiro.
    pub(crate) count: RefCell<Option<Count>>,
}

impl FindBar {
    fn key(&self) -> PatternKey {
        (self.query.clone(), self.options, self.regex)
    }

    /// Padrão da consulta: `None` com a consulta vazia, erro com a expressão
    /// regular inválida.
    pub(crate) fn pattern(&self) -> Option<Compiled> {
        if self.query.is_empty() {
            return None;
        }
        let key = self.key();
        let mut slot = self.pattern.borrow_mut();
        if slot.as_ref().is_none_or(|(cached, _)| *cached != key) {
            let compiled = compile(&self.query, self.options, self.regex);
            *slot = Some((key, compiled));
        }
        slot.as_ref().map(|(_, compiled)| compiled.clone())
    }

    /// Campo em edição.
    fn field_mut(&mut self) -> &mut String {
        match (self.field, self.replace.as_mut()) {
            (Field::Replace, Some(replace)) => replace,
            _ => &mut self.query,
        }
    }
}

fn compile(query: &str, options: SearchOptions, regex: bool) -> Compiled {
    Pattern::new(query, options, regex)
        .map(Rc::new)
        .map_err(|error| error.to_string())
}

/// Resultados contados para uma consulta numa revisão do texto.
#[derive(Debug, Clone)]
pub(crate) struct Count {
    key: (DocumentId, u64, PatternKey),
    pub(crate) matches: Vec<Range<usize>>,
    /// Onde a contagem continua; `None` quando terminou.
    next: Option<usize>,
    /// Cópia do texto enquanto a contagem não termina, para não copiar o
    /// documento a cada desenho.
    text: Option<Rc<str>>,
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
    pub(crate) regex: bool,
    pub(crate) replace: String,
}

/// Texto de um campo: só a primeira linha, sem caracteres de controle.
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
        self.open_bar(false);
    }

    /// Abre a barra com a linha de substituição (Ctrl+H). Com consulta, a
    /// digitação vai para a substituição.
    pub(super) fn open_replace(&mut self) {
        self.open_bar(true);
    }

    fn open_bar(&mut self, replace: bool) {
        let Some(id) = self.app.state.active() else {
            self.message = Some("Nenhum documento aberto para buscar.".into());
            return;
        };
        let Some(text) = self.texts.get(id) else {
            self.message = Some("O documento ainda não foi carregado.".into());
            return;
        };
        let rows_before = self.find_rows();
        self.interface.focus_editor();
        if let Some(bar) = self.find.as_mut() {
            // Com a barra aberta, Ctrl+F e Ctrl+H só trocam a linha de
            // substituição e o campo: a seleção já é o resultado da consulta.
            if replace {
                bar.replace
                    .get_or_insert_with(|| self.last_search.replace.clone());
                bar.field = if bar.query.is_empty() {
                    Field::Query
                } else {
                    Field::Replace
                };
            } else {
                if let Some(text) = bar.replace.take() {
                    self.last_search.replace = text;
                }
                bar.field = Field::Query;
            }
        } else {
            let selection = text.editor.selection();
            let selected = text.editor.selected_text();
            let (options, regex) = (self.last_search.options, self.last_search.regex);
            let query = if !selected.is_empty() && !selected.contains(['\n', '\r']) {
                // A seleção é texto literal: na expressão regular, escapa.
                let selected = clean(&selected);
                if regex {
                    Pattern::escape(&selected)
                } else {
                    selected
                }
            } else {
                self.last_search.query.clone()
            };
            let replace = replace.then(|| self.last_search.replace.clone());
            let field = if replace.is_some() && !query.is_empty() {
                Field::Replace
            } else {
                Field::Query
            };
            self.find = Some(FindBar {
                query,
                options,
                regex,
                replace,
                field,
                origin: Some((id, selection)),
                pattern: Default::default(),
                count: Default::default(),
            });
        }
        // A barra cobre linhas do texto: o cursor continua visível.
        let added = self.find_rows().saturating_sub(rows_before);
        if added > 0 {
            let (rows, columns) = self.viewport.get();
            self.viewport
                .set((rows.saturating_sub(added).max(1), columns));
            self.follow_cursor(id);
        }
    }

    /// Linhas que a barra ocupa (sem contar o limite da tela).
    fn find_rows(&self) -> usize {
        match &self.find {
            None => 0,
            Some(bar) if bar.replace.is_some() => 2,
            Some(_) => 1,
        }
    }

    /// Com a linha de substituição escondida (tela baixa demais), a digitação
    /// volta para a consulta.
    fn sync_find_field(&mut self) {
        let hidden = self.find_replace_hidden.get();
        if let Some(bar) = self.find.as_mut()
            && hidden
        {
            bar.field = Field::Query;
        }
    }

    /// A barra recebe teclas e texto: está aberta e o foco está no texto
    /// (com o explorador em foco, as teclas vão para ele).
    pub(super) fn find_active(&self) -> bool {
        self.find.is_some() && matches!(self.interface.focus(&self.app.state), Focus::Editor)
    }

    /// Fecha a barra e mantém a seleção.
    pub(super) fn close_find(&mut self) {
        if let Some(bar) = self.find.take() {
            let replace = bar
                .replace
                .unwrap_or_else(|| std::mem::take(&mut self.last_search.replace));
            self.last_search = LastSearch {
                query: bar.query,
                options: bar.options,
                regex: bar.regex,
                replace,
            };
        }
    }

    /// Tecla com a barra aberta. Devolve `false` para as teclas que seguem
    /// para o mapa normal (movimentos, salvar, paleta...).
    pub(super) fn find_key(&mut self, chord: Chord, repeat: bool) -> bool {
        let m = chord.modifiers;
        let plain = !m.control && !m.alt;
        // Tecla segurada repete só apagar e andar pelos resultados; os
        // atalhos da barra valem no toque.
        if repeat && !matches!(chord.key, Key::Backspace | Key::Enter | Key::Function(3)) {
            return match chord.key {
                Key::Escape | Key::Delete | Key::Tab => plain,
                Key::Char('c' | 'w' | 'r' | 'a') => m.alt && !m.control,
                Key::Char('f' | 'h') => m.control && !m.alt && !m.shift,
                _ => false,
            };
        }
        self.sync_find_field();
        let replacing = self
            .find
            .as_ref()
            .is_some_and(|bar| bar.field == Field::Replace);
        match chord.key {
            Key::Escape if plain => {
                self.swallow_repeat = true;
                self.close_find();
            }
            // Enter no campo de substituição troca o resultado selecionado.
            Key::Enter if plain && !m.shift && replacing => self.replace_with(false),
            Key::Enter | Key::Function(3) if plain => {
                let direction = if m.shift {
                    Direction::Backward
                } else {
                    Direction::Forward
                };
                self.find_step(direction);
            }
            Key::Backspace if plain => {
                if let Some(bar) = self.find.as_mut() {
                    bar.field_mut().pop();
                }
                if !replacing {
                    self.find_incremental();
                }
            }
            Key::Tab if plain => {
                if let Some(bar) = self.find.as_mut()
                    && bar.replace.is_some()
                    && !self.find_replace_hidden.get()
                {
                    bar.field = match bar.field {
                        Field::Query => Field::Replace,
                        Field::Replace => Field::Query,
                    };
                }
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
            Key::Char('r') if m.alt && !m.control => {
                if let Some(bar) = self.find.as_mut() {
                    bar.regex = !bar.regex;
                }
                self.find_incremental();
            }
            Key::Char('a') if m.alt && !m.control => self.replace_with(true),
            // Ctrl+F e Ctrl+H com a barra aberta pegam a seleção de novo.
            // Ctrl+Shift+F segue para o mapa normal (busca no projeto).
            Key::Char('f') if m.control && !m.alt && !m.shift => self.open_find(),
            Key::Char('h') if m.control && !m.alt && !m.shift => self.open_replace(),
            // Teclas que editariam o documento ficam na barra.
            Key::Delete if plain => {}
            _ => return false,
        }
        true
    }

    /// Texto digitado ou colado no campo em edição.
    pub(super) fn find_text(&mut self, text: &str) {
        self.sync_find_field();
        let text = clean(text);
        let Some(bar) = self.find.as_mut().filter(|_| !text.is_empty()) else {
            return;
        };
        bar.field_mut().push_str(&text);
        if bar.field == Field::Query {
            self.find_incremental();
        }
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

    /// Guarda a seleção atual como novo ponto de partida da busca.
    fn find_moved(&mut self, id: DocumentId) {
        let selection = self.texts.get(id).map(|text| text.editor.selection());
        if let (Some(bar), Some(selection)) = (self.find.as_mut(), selection) {
            bar.origin = Some((id, selection));
        }
        self.follow_cursor(id);
    }

    /// Procura de novo a partir do início da busca, a cada mudança na consulta
    /// ou nas opções. Sem resultado (ou com a expressão inválida), a seleção
    /// volta ao ponto de partida.
    fn find_incremental(&mut self) {
        self.message = None;
        let Some(id) = self.app.state.active() else {
            return;
        };
        let Some(origin) = self.find_origin(id) else {
            return;
        };
        let Some(pattern) = self.find.as_ref().map(FindBar::pattern) else {
            return;
        };
        let _ = self.texts.edit(&mut self.app.state, id, |editor| {
            let Some(Ok(pattern)) = pattern else {
                editor.set_selection(origin);
                return;
            };
            editor.set_selection(Selection::cursor(origin.range().start));
            if editor.find_pattern(&pattern, Direction::Forward).is_none() {
                editor.set_selection(origin);
            }
        });
        self.follow_cursor(id);
    }

    /// Padrão da barra aberta ou, com ela fechada, da última busca.
    fn current_pattern(&self) -> Option<Compiled> {
        match &self.find {
            Some(bar) => bar.pattern(),
            None if self.last_search.query.is_empty() => None,
            None => Some(compile(
                &self.last_search.query,
                self.last_search.options,
                self.last_search.regex,
            )),
        }
    }

    /// Próximo ou anterior resultado (Enter, F3 e Shift com eles). Com a barra
    /// fechada, repete a última busca.
    pub(super) fn find_step(&mut self, direction: Direction) {
        self.message = None;
        let Some(id) = self.app.state.active() else {
            return;
        };
        let pattern = match self.current_pattern() {
            None => {
                if self.find.is_none() {
                    self.open_find();
                }
                return;
            }
            Some(Err(error)) => {
                self.message = Some(format!("Expressão regular inválida: {error}."));
                return;
            }
            Some(Ok(pattern)) => pattern,
        };
        let found = self
            .texts
            .edit(&mut self.app.state, id, |editor| {
                editor.find_pattern(&pattern, direction).is_some()
            })
            .unwrap_or(false);
        if found {
            self.find_moved(id);
        } else if self.find.is_none() {
            let query = text_preview(&self.last_search.query);
            self.message = Some(format!("Nenhum resultado para “{query}”."));
        }
    }

    /// Substitui o resultado selecionado e vai ao próximo, ou todos os
    /// resultados num passo de desfazer.
    fn replace_with(&mut self, all: bool) {
        self.message = None;
        let Some(id) = self.app.state.active() else {
            return;
        };
        let Some(bar) = self.find.as_ref() else {
            return;
        };
        let Some(replacement) = bar.replace.clone() else {
            self.message = Some("Para substituir, abra a barra com Ctrl+H.".into());
            return;
        };
        let pattern = match bar.pattern() {
            None => return,
            Some(Err(error)) => {
                self.message = Some(format!("Expressão regular inválida: {error}."));
                return;
            }
            Some(Ok(pattern)) => pattern,
        };
        let result = self.texts.edit(&mut self.app.state, id, |editor| {
            if all {
                editor.replace_all_pattern(&pattern, &replacement)
            } else {
                usize::from(editor.replace_current(&pattern, &replacement))
            }
        });
        match result {
            Ok(count) => {
                if all {
                    self.message = Some(match count {
                        0 => "Nenhum resultado para substituir.".into(),
                        1 => "1 substituição.".into(),
                        n => format!("{n} substituições."),
                    });
                }
                self.find_moved(id);
            }
            Err(StateError::ReadOnly(_)) => {
                self.message =
                    Some("Documento somente leitura: dá para buscar, não substituir.".into());
            }
            Err(error) => self.message = Some(self.describe(&error)),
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
    /// contagem por até `budget`. `None` sem consulta ou com a expressão
    /// inválida.
    pub(crate) fn find_count(&self, id: DocumentId, budget: Duration) -> Option<Count> {
        let bar = self.find.as_ref()?;
        let editor = &self.texts.get(id)?.editor;
        let pattern = bar.pattern()?.ok()?;
        let key = (id, editor.buffer().revision(), bar.key());
        let mut slot = bar.count.borrow_mut();
        if slot.as_ref().is_none_or(|count| count.key != key) {
            *slot = Some(Count {
                key,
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
                // O literal busca em pedaços, com o prazo entre eles. A
                // expressão regular não tem como parar no fim do pedaço sem
                // refazer a busca até o fim do texto: busca até o próximo
                // resultado de uma vez (cada trecho é lido uma vez só).
                let mut end = if pattern.is_regex() {
                    text.len() + 1
                } else {
                    (from + COUNT_CHUNK).min(text.len() + 1)
                };
                while end <= text.len() && !text.is_char_boundary(end) {
                    end += 1;
                }
                match pattern.find_between(&text, from..end) {
                    Some(found) => {
                        // Resultados vazios são pulados pelo padrão, mas
                        // avançar ao menos um byte evita laço infinito.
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

/// Consulta curta para mensagens.
fn text_preview(query: &str) -> String {
    let mut preview: String = query.chars().take(40).collect();
    if preview.len() < query.len() {
        preview.push('…');
    }
    preview
}

/// Resultados de `pattern` dentro do trecho visível `slice`, que começa no
/// byte `offset` do texto.
pub(crate) fn visible_matches(slice: &str, offset: usize, pattern: &Pattern) -> Vec<Range<usize>> {
    pattern
        .find_all(slice)
        .into_iter()
        .map(|found| found.start + offset..found.end + offset)
        .collect()
}
