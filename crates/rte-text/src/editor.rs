//! Editor de texto: buffer, seleção e histórico juntos (J.05 a J.09).

use crate::{
    buffer::{Buffer, Position},
    edit::{Change, Transaction},
    history::{EditKind, Entry, History},
    line_ending::{self, LineEnding},
    pattern::Pattern,
    search::{self, SearchOptions},
    selection::Selection,
    storage::{RopeStorage, TextStorage},
    unicode::{is_grapheme_boundary, next_grapheme_boundary, prev_grapheme_boundary},
};
use std::ops::Range;

/// Preferências de edição, vindas das configurações `text.*` do editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EditOptions {
    /// Largura da tabulação em colunas.
    pub tab_width: usize,
    /// Recuar com tabulações em vez de espaços.
    pub indent_with_tabs: bool,
    /// Nova linha copia o recuo da linha atual.
    pub auto_indent: bool,
}

impl Default for EditOptions {
    fn default() -> Self {
        Self {
            tab_width: 4,
            indent_with_tabs: false,
            auto_indent: true,
        }
    }
}

impl EditOptions {
    /// Texto de um nível de recuo.
    pub fn indent_unit(&self) -> String {
        if self.indent_with_tabs {
            "\t".into()
        } else {
            " ".repeat(self.tab_width.max(1))
        }
    }
}

/// Ajustes feitos no texto antes de salvar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SaveOptions {
    /// Remove espaços e tabulações no fim das linhas.
    pub trim_trailing_whitespace: bool,
    /// Garante que um texto não vazio termine com uma quebra de linha.
    pub insert_final_newline: bool,
}

/// Direção de uma busca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

/// Texto editável com um cursor, seleção e histórico.
///
/// O cursor sempre fica em uma fronteira de grafema. Subir e descer lembram a
/// coluna de tela de onde o movimento começou.
#[derive(Debug, Clone, Default)]
pub struct TextEditor<S: TextStorage = RopeStorage> {
    buffer: Buffer<S>,
    selection: Selection,
    /// Coluna de tela lembrada entre movimentos verticais.
    preferred_column: Option<usize>,
    history: History,
    options: EditOptions,
}

impl<S: TextStorage> TextEditor<S> {
    /// Editor sobre um buffer, com o cursor no início.
    pub fn new(buffer: Buffer<S>, options: EditOptions) -> Self {
        Self {
            buffer,
            selection: Selection::default(),
            preferred_column: None,
            history: History::default(),
            options,
        }
    }

    /// Editor com o conteúdo de um arquivo. Veja [`Buffer::from_text`].
    pub fn from_text(text: &str, fallback: LineEnding, options: EditOptions) -> Self {
        Self::new(Buffer::from_text(text, fallback), options)
    }

    pub fn buffer(&self) -> &Buffer<S> {
        &self.buffer
    }

    pub fn text(&self) -> String {
        self.buffer.text()
    }

    pub fn options(&self) -> EditOptions {
        self.options
    }

    pub fn set_options(&mut self, options: EditOptions) {
        self.options = options;
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn selection(&self) -> Selection {
        self.selection
    }

    /// Posição do cursor.
    pub fn cursor(&self) -> Position {
        self.buffer.position_of(self.selection.head)
    }

    /// Texto selecionado.
    pub fn selected_text(&self) -> String {
        self.buffer.slice(self.selection.range())
    }

    /// Define a seleção. Pontas fora do texto vão para o fim e pontas no meio
    /// de um grafema voltam para o início dele.
    pub fn set_selection(&mut self, selection: Selection) {
        let fix = |byte: usize| self.snap(byte);
        self.selection = selection.map(fix);
        self.preferred_column = None;
        self.history.break_group();
    }

    /// Indica se o texto está como no último [`TextEditor::mark_saved`].
    pub fn is_modified(&self) -> bool {
        !self.history.is_saved()
    }

    /// Marca o texto atual como salvo.
    pub fn mark_saved(&mut self) {
        self.history.mark_saved();
    }

    /// Indica que nenhum estado do histórico corresponde mais ao arquivo, por
    /// exemplo quando o usuário mantém a versão do editor depois de o arquivo
    /// mudar fora dele.
    pub fn forget_saved(&mut self) {
        self.history.forget_saved();
    }

    // Movimento.

    pub fn move_left(&mut self, extend: bool) {
        let head = if !extend && !self.selection.is_empty() {
            self.selection.range().start
        } else {
            prev_grapheme_boundary(self.buffer.storage(), self.selection.head)
        };
        self.move_to(head, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        let head = if !extend && !self.selection.is_empty() {
            self.selection.range().end
        } else {
            next_grapheme_boundary(self.buffer.storage(), self.selection.head)
        };
        self.move_to(head, extend);
    }

    /// Início da palavra anterior.
    pub fn move_word_left(&mut self, extend: bool) {
        let text = self.buffer.storage();
        let mut at = self.selection.head;
        while at > 0 && class(text, prev_grapheme_boundary(text, at)) == CharClass::Space {
            at = prev_grapheme_boundary(text, at);
        }
        if at > 0 {
            let kind = class(text, prev_grapheme_boundary(text, at));
            while at > 0 && class(text, prev_grapheme_boundary(text, at)) == kind {
                at = prev_grapheme_boundary(text, at);
            }
        }
        self.move_to(at, extend);
    }

    /// Fim da palavra seguinte.
    pub fn move_word_right(&mut self, extend: bool) {
        let text = self.buffer.storage();
        let len = text.len_bytes();
        let mut at = self.selection.head;
        while at < len && class(text, at) == CharClass::Space {
            at = next_grapheme_boundary(text, at);
        }
        if at < len {
            let kind = class(text, at);
            while at < len && class(text, at) == kind {
                at = next_grapheme_boundary(text, at);
            }
        }
        self.move_to(at, extend);
    }

    pub fn move_up(&mut self, extend: bool) {
        self.move_lines(-1, extend);
    }

    pub fn move_down(&mut self, extend: bool) {
        self.move_lines(1, extend);
    }

    /// Sobe (negativo) ou desce várias linhas, mantendo a coluna de tela.
    /// Na primeira linha, subir vai ao início; na última, descer vai ao fim.
    pub fn move_lines(&mut self, delta: isize, extend: bool) {
        let tab = self.options.tab_width;
        let head = self.selection.head;
        let column = self
            .preferred_column
            .unwrap_or_else(|| self.buffer.visual_column(head, tab));
        let line = self.buffer.byte_to_line(head);
        let last = self.buffer.len_lines() - 1;
        let target = line.checked_add_signed(delta);
        let byte = match target {
            None => 0,
            Some(target) if target > last => self.buffer.len_bytes(),
            Some(target) => self.buffer.byte_at_visual_column(target, column, tab),
        };
        self.selection = self.selection.moved(byte, extend);
        self.preferred_column = Some(column);
        self.history.break_group();
    }

    /// Início da linha. Alterna entre o primeiro caractere que não é espaço e
    /// a coluna zero.
    pub fn move_line_start(&mut self, extend: bool) {
        let line = self.buffer.byte_to_line(self.selection.head);
        let range = self.buffer.line_range(line);
        let indent = leading_whitespace(&self.buffer.line(line)).len();
        let first = range.start + indent;
        let head = if self.selection.head == first {
            range.start
        } else {
            first
        };
        self.move_to(head, extend);
    }

    pub fn move_line_end(&mut self, extend: bool) {
        let line = self.buffer.byte_to_line(self.selection.head);
        self.move_to(self.buffer.line_range(line).end, extend);
    }

    pub fn move_document_start(&mut self, extend: bool) {
        self.move_to(0, extend);
    }

    pub fn move_document_end(&mut self, extend: bool) {
        self.move_to(self.buffer.len_bytes(), extend);
    }

    pub fn select_all(&mut self) {
        self.set_selection(Selection::new(0, self.buffer.len_bytes()));
    }

    // Edição.

    /// Insere texto no lugar da seleção, como ao digitar.
    pub fn insert(&mut self, text: &str) {
        self.insert_as(text, false);
    }

    /// Cola texto no lugar da seleção, sempre como um passo próprio de
    /// desfazer, sem se juntar à digitação antes ou depois.
    pub fn paste(&mut self, text: &str) {
        self.insert_as(text, true);
    }

    fn insert_as(&mut self, text: &str, pasted: bool) {
        let text = line_ending::normalize(text);
        if text.is_empty() && self.selection.is_empty() {
            return;
        }
        let range = self.selection.range();
        let kind = if !pasted && (range.is_empty() && !text.contains('\n') || text == "\n") {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        let change = Change {
            start: range.start,
            removed: self.buffer.slice(range.clone()),
            inserted: text.into_owned(),
        };
        let after = Selection::cursor(change.inserted_end());
        self.commit(Transaction::single(change), after, kind);
    }

    /// Nova linha, copiando o recuo da linha atual quando `auto_indent` vale.
    pub fn newline(&mut self) {
        let mut text = String::from("\n");
        if self.options.auto_indent {
            let start = self.selection.range().start;
            let line = self.buffer.line(self.buffer.byte_to_line(start));
            let column = start
                - self
                    .buffer
                    .line_range(self.buffer.byte_to_line(start))
                    .start;
            text.push_str(leading_whitespace(&line[..column]));
        }
        self.insert(&text);
    }

    /// Apaga a seleção ou o grafema antes do cursor (Backspace).
    pub fn delete_backward(&mut self) {
        let range = if self.selection.is_empty() {
            let head = self.selection.head;
            prev_grapheme_boundary(self.buffer.storage(), head)..head
        } else {
            self.selection.range()
        };
        self.delete(range, EditKind::DeleteBackward);
    }

    /// Apaga a seleção ou o grafema depois do cursor (Delete).
    pub fn delete_forward(&mut self) {
        let range = if self.selection.is_empty() {
            let head = self.selection.head;
            head..next_grapheme_boundary(self.buffer.storage(), head)
        } else {
            self.selection.range()
        };
        self.delete(range, EditKind::DeleteForward);
    }

    /// Recua as linhas da seleção um nível.
    pub fn indent(&mut self) {
        let unit = self.options.indent_unit();
        let lines = self.selected_lines();
        let mut starts = Vec::new();
        let mut transaction = Transaction::new();
        for line in lines.rev() {
            let range = self.buffer.line_range(line);
            if range.is_empty() && self.selection_spans_lines() {
                continue;
            }
            starts.push(range.start);
            transaction.push(Change::insert(range.start, unit.clone()));
        }
        // O recuo entra antes do cursor mesmo quando ele está no início da linha.
        let shift = |byte: usize| byte + unit.len() * starts.iter().filter(|&&s| s <= byte).count();
        let after = self.selection.map(shift);
        self.commit(transaction, after, EditKind::Other);
    }

    /// Desfaz um nível de recuo das linhas da seleção.
    pub fn outdent(&mut self) {
        let width = self.options.tab_width.max(1);
        let lines = self.selected_lines();
        let mut transaction = Transaction::new();
        for line in lines.rev() {
            let text = self.buffer.line(line);
            let removed = if text.starts_with('\t') {
                1
            } else {
                text.bytes().take(width).take_while(|&b| b == b' ').count()
            };
            if removed > 0 {
                let start = self.buffer.line_range(line).start;
                transaction.push(Change {
                    start,
                    removed: text[..removed].to_owned(),
                    inserted: String::new(),
                });
            }
        }
        self.commit_mapped(transaction);
    }

    /// Duplica as linhas da seleção logo abaixo delas.
    pub fn duplicate_lines(&mut self) {
        let lines = self.selected_lines();
        let start = self.buffer.line_range(*lines.start()).start;
        let end = self.buffer.line_range(*lines.end()).end;
        let block = self.buffer.slice(start..end);
        let change = Change::insert(end, format!("\n{block}"));
        let offset = block.len() + 1;
        let after = self.selection.map(|byte| byte + offset);
        self.commit(Transaction::single(change), after, EditKind::Other);
    }

    /// Move as linhas da seleção uma linha para cima.
    pub fn move_lines_up(&mut self) {
        let lines = self.selected_lines();
        if *lines.start() == 0 {
            return;
        }
        let above = self.buffer.line_range(lines.start() - 1);
        let end = self.buffer.line_range(*lines.end()).end;
        let block = self.buffer.slice(above.end + 1..end);
        let line_above = self.buffer.slice(above.clone());
        let change = Change {
            start: above.start,
            removed: self.buffer.slice(above.start..end),
            inserted: format!("{block}\n{line_above}"),
        };
        let shift = line_above.len() + 1;
        let after = self.selection.map(|byte| byte - shift);
        self.commit(Transaction::single(change), after, EditKind::Other);
    }

    /// Move as linhas da seleção uma linha para baixo.
    pub fn move_lines_down(&mut self) {
        let lines = self.selected_lines();
        if *lines.end() + 1 >= self.buffer.len_lines() {
            return;
        }
        let start = self.buffer.line_range(*lines.start()).start;
        let below = self.buffer.line_range(lines.end() + 1);
        let block = self.buffer.slice(start..below.start - 1);
        let line_below = self.buffer.slice(below.clone());
        let change = Change {
            start,
            removed: self.buffer.slice(start..below.end),
            inserted: format!("{line_below}\n{block}"),
        };
        let shift = line_below.len() + 1;
        let after = self.selection.map(|byte| byte + shift);
        self.commit(Transaction::single(change), after, EditKind::Other);
    }

    /// Desfaz a última entrada do histórico. Devolve se havia o que desfazer.
    pub fn undo(&mut self) -> bool {
        let Some(entry) = self.history.undo() else {
            return false;
        };
        let (transaction, before) = (entry.transaction.inverse(), entry.before);
        transaction.apply(&mut self.buffer);
        self.selection = before;
        self.preferred_column = None;
        true
    }

    /// Refaz a última entrada desfeita. Devolve se havia o que refazer.
    pub fn redo(&mut self) -> bool {
        let Some(entry) = self.history.redo() else {
            return false;
        };
        let (transaction, after) = (entry.transaction.clone(), entry.after);
        transaction.apply(&mut self.buffer);
        self.selection = after;
        self.preferred_column = None;
        true
    }

    // Busca.

    /// Seleciona o próximo resultado a partir do cursor, voltando ao início ou
    /// ao fim quando preciso. Devolve o resultado selecionado.
    pub fn find(
        &mut self,
        query: &str,
        options: SearchOptions,
        direction: Direction,
    ) -> Option<Range<usize>> {
        let text = self.buffer.text();
        let query = line_ending::normalize(query);
        let range = self.selection.range();
        let found = match direction {
            Direction::Forward => search::find_next(&text, &query, range.end, options),
            Direction::Backward => search::find_previous(&text, &query, range.start, options),
        }?;
        self.set_selection(Selection::new(found.start, found.end));
        Some(found)
    }

    /// Como [`Self::find`], com um [`Pattern`] (literal ou expressão regular).
    pub fn find_pattern(
        &mut self,
        pattern: &Pattern,
        direction: Direction,
    ) -> Option<Range<usize>> {
        let text = self.buffer.text();
        let range = self.selection.range();
        let found = match direction {
            Direction::Forward => pattern.find_next(&text, range.end),
            Direction::Backward => pattern.find_previous(&text, range.start),
        }?;
        self.set_selection(Selection::new(found.start, found.end));
        Some(found)
    }

    /// Substitui a seleção, se ela for exatamente um resultado de `pattern`,
    /// numa entrada do histórico, e seleciona o próximo resultado. Sem
    /// seleção que seja resultado, só seleciona o próximo. Devolve se
    /// substituiu.
    pub fn replace_current(&mut self, pattern: &Pattern, replacement: &str) -> bool {
        let text = self.buffer.text();
        let range = self.selection.range();
        let current = pattern
            .find_from(&text, range.start)
            .filter(|found| *found == range);
        let Some(found) = current else {
            self.find_pattern(pattern, Direction::Forward);
            return false;
        };
        let inserted = pattern
            .expand(&text, found.clone(), replacement)
            .into_owned();
        let end = found.start + inserted.len();
        let mut transaction = Transaction::new();
        transaction.push(Change {
            start: found.start,
            removed: text[found.clone()].to_owned(),
            inserted,
        });
        self.commit(transaction, Selection::cursor(end), EditKind::Other);
        self.history.break_group();
        self.find_pattern(pattern, Direction::Forward);
        true
    }

    /// Como [`Self::replace_all`], com um [`Pattern`]: na expressão regular, a
    /// substituição usa os grupos (`$1`).
    pub fn replace_all_pattern(&mut self, pattern: &Pattern, replacement: &str) -> usize {
        let text = self.buffer.text();
        let found = pattern.find_all(&text);
        let mut transaction = Transaction::new();
        for range in found.iter().rev() {
            transaction.push(Change {
                start: range.start,
                removed: text[range.clone()].to_owned(),
                inserted: pattern
                    .expand(&text, range.clone(), replacement)
                    .into_owned(),
            });
        }
        self.commit_mapped(transaction);
        found.len()
    }

    /// Troca vários trechos de uma vez, num único passo de desfazer, e põe o
    /// cursor no fim do texto inserido pela troca `main`. Os trechos valem
    /// para o texto atual e não podem se sobrepor; fora do texto, fora de um
    /// limite de caractere ou sobrepostos, nada muda e a resposta é `false`.
    pub fn replace_ranges(&mut self, edits: &[(Range<usize>, String)], main: usize) -> bool {
        let len = self.buffer.len_bytes();
        if main >= edits.len() {
            return false;
        }
        for (range, _) in edits {
            if range.start > range.end
                || range.end > len
                || self.buffer.floor_char_boundary(range.start) != range.start
                || self.buffer.floor_char_boundary(range.end) != range.end
            {
                return false;
            }
        }
        let mut order: Vec<usize> = (0..edits.len()).collect();
        order.sort_by_key(|&index| (edits[index].0.start, edits[index].0.end));
        for pair in order.windows(2) {
            if edits[pair[0]].0.end > edits[pair[1]].0.start {
                return false;
            }
        }
        // Do fim para o começo: cada troca vale para o texto como está.
        let mut transaction = Transaction::new();
        let mut shift: isize = 0;
        let mut cursor = 0;
        for &index in &order {
            let (range, text) = &edits[index];
            let inserted = line_ending::normalize(text).into_owned();
            if index == main {
                cursor = (range.start as isize + shift) as usize + inserted.len();
            }
            shift += inserted.len() as isize - range.len() as isize;
        }
        for &index in order.iter().rev() {
            let (range, text) = &edits[index];
            let change = Change {
                start: range.start,
                removed: self.buffer.slice(range.clone()),
                inserted: line_ending::normalize(text).into_owned(),
            };
            if change.removed != change.inserted {
                transaction.push(change);
            }
        }
        self.commit(transaction, Selection::cursor(cursor), EditKind::Other);
        true
    }

    /// Substitui todos os resultados numa única entrada do histórico.
    /// Devolve quantos foram substituídos.
    pub fn replace_all(&mut self, query: &str, replacement: &str, options: SearchOptions) -> usize {
        let text = self.buffer.text();
        let found = search::find_all(&text, &line_ending::normalize(query), options);
        let replacement = line_ending::normalize(replacement);
        let mut transaction = Transaction::new();
        for range in found.iter().rev() {
            transaction.push(Change {
                start: range.start,
                removed: text[range.clone()].to_owned(),
                inserted: replacement.clone().into_owned(),
            });
        }
        self.commit_mapped(transaction);
        found.len()
    }

    // Salvamento.

    /// Aplica os ajustes de salvamento como uma entrada do histórico e devolve
    /// o texto a gravar, com o fim de linha do buffer.
    pub fn prepare_save(&mut self, options: SaveOptions) -> String {
        let mut transaction = Transaction::new();
        let mut removed = 0;
        if options.trim_trailing_whitespace {
            for line in (0..self.buffer.len_lines()).rev() {
                let range = self.buffer.line_range(line);
                let text = self.buffer.slice(range.clone());
                let kept = text.trim_end_matches([' ', '\t']).len();
                if kept < text.len() {
                    removed += text.len() - kept;
                    transaction.push(Change {
                        start: range.start + kept,
                        removed: text[kept..].to_owned(),
                        inserted: String::new(),
                    });
                }
            }
        }
        // Aparar não remove quebras de linha, então o último caractere só muda
        // se a última linha inteira for de espaços.
        let trimmed_len = self.buffer.len_bytes() - removed;
        if options.insert_final_newline && trimmed_len > 0 {
            let last = self.buffer.line_range(self.buffer.len_lines() - 1);
            let last_is_blank = self
                .buffer
                .slice(last.clone())
                .trim_matches([' ', '\t'])
                .is_empty();
            let ends_with_newline =
                last.is_empty() || (last_is_blank && options.trim_trailing_whitespace);
            if !ends_with_newline {
                transaction.push(Change::insert(trimmed_len, "\n"));
            }
        }
        self.commit_mapped(transaction);
        self.buffer.serialize()
    }

    // Auxiliares.

    fn snap(&self, byte: usize) -> usize {
        let text = self.buffer.storage();
        let byte = self.buffer.floor_char_boundary(byte);
        if is_grapheme_boundary(text, byte) {
            byte
        } else {
            prev_grapheme_boundary(text, byte)
        }
    }

    fn move_to(&mut self, head: usize, extend: bool) {
        self.selection = self.selection.moved(head, extend);
        self.preferred_column = None;
        self.history.break_group();
    }

    fn delete(&mut self, range: Range<usize>, kind: EditKind) {
        if range.is_empty() {
            return;
        }
        let kind = if self.selection.is_empty() {
            kind
        } else {
            EditKind::Other
        };
        let change = Change {
            start: range.start,
            removed: self.buffer.slice(range.clone()),
            inserted: String::new(),
        };
        self.commit(
            Transaction::single(change),
            Selection::cursor(range.start),
            kind,
        );
    }

    /// Linhas tocadas pela seleção. Uma seleção que termina no início de uma
    /// linha não inclui essa linha.
    fn selected_lines(&self) -> std::ops::RangeInclusive<usize> {
        let range = self.selection.range();
        let first = self.buffer.byte_to_line(range.start);
        let mut last = self.buffer.byte_to_line(range.end);
        if last > first && self.buffer.line_range(last).start == range.end {
            last -= 1;
        }
        first..=last
    }

    fn selection_spans_lines(&self) -> bool {
        let lines = self.selected_lines();
        lines.start() != lines.end()
    }

    /// Aplica a transação e leva a seleção junto com o texto.
    fn commit_mapped(&mut self, transaction: Transaction) {
        let after = self.selection.map(|byte| transaction.map(byte));
        self.commit(transaction, after, EditKind::Other);
    }

    fn commit(&mut self, transaction: Transaction, after: Selection, kind: EditKind) {
        if transaction.is_empty() {
            // Nada mudou no texto (por exemplo, trocar duas linhas iguais), mas
            // a seleção ainda segue a edição.
            self.selection = after.map(|byte| self.snap(byte));
            self.preferred_column = None;
            self.history.break_group();
            return;
        }
        transaction.apply(&mut self.buffer);
        let before = self.selection;
        self.selection = after.map(|byte| self.snap(byte));
        self.preferred_column = None;
        self.history.record(Entry {
            transaction,
            before,
            after: self.selection,
            kind,
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Space,
    Word,
    Punctuation,
}

/// Classe do grafema que começa no byte, para movimentos por palavra.
fn class<S: TextStorage>(text: &S, byte: usize) -> CharClass {
    let (chunk, start) = text.chunk_at(byte);
    match chunk[byte - start..].chars().next() {
        Some(c) if c.is_whitespace() => CharClass::Space,
        Some(c) if c.is_alphanumeric() || c == '_' => CharClass::Word,
        _ => CharClass::Punctuation,
    }
}

fn leading_whitespace(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}
