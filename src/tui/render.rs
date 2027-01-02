//! Desenho do visualizador (K.03, K.04, K.07 a K.09).

use super::completion::COMPLETION_ROWS;
use super::navigation::HOVER_LINES;
use super::{
    HIGHLIGHT_DRAW_BUDGET, PALETTE_ROWS, Viewer,
    dialog::DialogView,
    find::{self, COUNT_DRAW_BUDGET, Field},
    keys::HINT,
    mouse::{Hits, PaletteHit, TextHit},
    text,
};
use crate::highlight::Highlighter;
use crate::lsp::diagnostics::Severity;
use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
};
use rats_theme::Theme;
use rats_widgets::{
    Draw,
    core::{WidgetId, components::Tabs},
    tui::theme::widget_theme,
};
use rte_core::{
    app::{LoadState, Tab},
    modes::Region,
    ui::{Alignment, EntryKind, Focus, Level, PanelId},
};
use std::path::Path;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Largura do explorador em colunas.
pub const EXPLORER_WIDTH: u16 = 30;

fn ui(theme: &Theme, role: &str) -> Color {
    theme
        .ui(role)
        .or_else(|| theme.ui("foreground"))
        .unwrap_or(Color::Reset)
}

/// Largura do painel Busca: mais largo que o explorador quando há espaço,
/// para caber o texto das linhas.
fn search_width(body_width: u16) -> u16 {
    if body_width >= 100 {
        44
    } else {
        EXPLORER_WIDTH
    }
}

/// O explorador cabe num corpo com esta largura.
pub fn explorer_fits(body_width: u16) -> bool {
    body_width > EXPLORER_WIDTH + 10
}

/// Escreve `text` cortado em `width` colunas. Controles e marcas de direção
/// (nomes de arquivo, avisos) aparecem como `·`, como no texto.
fn put(buffer: &mut Buffer, x: u16, y: u16, text: &str, width: u16, style: Style) -> u16 {
    if width == 0 {
        return x;
    }
    let text = text::sanitize(text);
    buffer.set_stringn(x, y, &text, usize::from(width), style).0
}

pub fn draw(viewer: &Viewer, frame: &mut Frame<'_>) {
    let area = frame.area();
    let theme = &viewer.theme;
    let state = &viewer.app.state;
    let base = theme.base_style();
    let buffer = frame.buffer_mut();
    buffer.set_style(area, base);
    // A geometria clicável é refeita a cada desenho (K.10).
    *viewer.hits.borrow_mut() = Hits::default();

    let regions = state.modes();
    let tabs = state.tabs();
    let show_tabs = regions.is_visible(Region::Tabs) && !tabs.is_empty();
    let notice = notice(viewer);
    let show_status = regions.is_visible(Region::StatusBar);
    let [tabs_area, body, notice_area, status_area] = Layout::vertical([
        Constraint::Length(u16::from(show_tabs)),
        Constraint::Fill(1),
        Constraint::Length(u16::from(notice.is_some())),
        Constraint::Length(u16::from(show_status)),
    ])
    .areas(area);

    let panels = viewer.interface.visible_panels(state);
    let fits = explorer_fits(body.width);
    let explorer_visible =
        viewer.interface.explorer().is_some() && panels.contains(&PanelId::Explorer) && fits;
    // O painel Busca divide a região lateral com o explorador (L.3).
    let search_visible = viewer.root.is_some() && panels.contains(&PanelId::Search) && fits;
    viewer.body_width.set(body.width);
    let side_width = if explorer_visible {
        EXPLORER_WIDTH
    } else if search_visible {
        search_width(body.width)
    } else {
        0
    };
    let [explorer_area, text_area] =
        Layout::horizontal([Constraint::Length(side_width), Constraint::Fill(1)]).areas(body);

    if show_tabs {
        draw_tabs(viewer, &tabs, tabs_area, buffer);
    }
    if explorer_visible {
        draw_explorer(viewer, explorer_area, buffer);
    }
    let search_cursor = search_visible
        .then(|| draw_search(viewer, explorer_area, buffer))
        .flatten();
    // A barra de busca ocupa a última linha da área de texto (L.1).
    let [text_area, find_area] = Layout::vertical([
        Constraint::Fill(1),
        Constraint::Length(match &viewer.find {
            // Com a substituição, a barra tem duas linhas (L.2).
            Some(bar) if bar.replace.is_some() && text_area.height > 2 => 2,
            Some(_) if text_area.height > 1 => 1,
            _ => 0,
        }),
    ])
    .areas(text_area);
    viewer.find_replace_hidden.set(
        viewer
            .find
            .as_ref()
            .is_some_and(|bar| bar.replace.is_some() && find_area.height < 2),
    );
    let cursor = draw_text(viewer, text_area, buffer);
    if let Some(position) = cursor {
        draw_hover(viewer, text_area, position, buffer);
        draw_completion(viewer, text_area, position, buffer);
    }
    let find_cursor = (find_area.height > 0)
        .then(|| draw_find(viewer, find_area, buffer))
        .flatten();
    if let Some((text, level)) = notice {
        let color = match level {
            Level::Error => ui(theme, "error"),
            Level::Warning => ui(theme, "warning"),
            Level::Info => ui(theme, "info"),
        };
        let style = Style::default().fg(color).bg(ui(theme, "surface"));
        buffer.set_style(notice_area, style);
        put(
            buffer,
            notice_area.x + 1,
            notice_area.y,
            &text,
            notice_area.width.saturating_sub(2),
            style,
        );
    }
    if show_status {
        draw_status(viewer, status_area, buffer);
    }
    let palette_cursor = draw_palette(viewer, area, buffer);
    let dialog = viewer.dialog_view();
    let dialog_cursor = dialog.as_ref().and_then(|dialog| {
        let (cursor, buttons) = draw_dialog(theme, dialog, area, buffer);
        viewer.hits.borrow_mut().buttons = buttons;
        cursor
    });
    viewer.depth.adapt_buffer(buffer);
    // Com um diálogo aberto, o cursor fica no campo dele (ou some); com a
    // paleta, na consulta.
    let cursor = if dialog.is_some() {
        dialog_cursor
    } else {
        palette_cursor.or(search_cursor).or(find_cursor).or(cursor)
    };
    if let Some(position) = cursor {
        frame.set_cursor_position(position);
        // A janela não desenha o cursor do terminal: a célula dele vira um
        // bloco com as cores trocadas.
        if viewer.window
            && let Some(cell) = frame.buffer_mut().cell_mut(position)
        {
            cell.modifier.insert(Modifier::REVERSED);
        }
    }
}

/// Aviso mais importante: confirmação pendente, mensagem do último atalho ou a
/// notificação mais recente.
fn notice(viewer: &Viewer) -> Option<(String, Level)> {
    if let Some(message) = &viewer.message {
        return Some((message.clone(), Level::Info));
    }
    viewer
        .interface
        .notifications()
        .items()
        .last()
        .map(|notification| (notification.message.clone(), notification.level))
        // Sem outro aviso, o diagnóstico sob o cursor (N.1).
        .or_else(|| {
            viewer.diagnostic_at_cursor().map(|(severity, text)| {
                let level = match severity {
                    Severity::Error => Level::Error,
                    Severity::Warning => Level::Warning,
                    Severity::Information | Severity::Hint => Level::Info,
                };
                (text, level)
            })
        })
}

fn draw_tabs(viewer: &Viewer, tabs: &[Tab], area: Rect, buffer: &mut Buffer) {
    let titles = tabs
        .iter()
        .map(|tab| {
            let mut title = text::sanitize(&tab.title).into_owned();
            if tab.modified {
                title.push_str(" ●");
            }
            if tab.read_only {
                title.push_str(" 🔒");
            }
            title
        })
        .collect::<Vec<String>>();
    // Colunas de cada aba, como o widget as desenha: " título " e um
    // separador de uma coluna entre elas.
    let mut x = area.x;
    let mut ranges = Vec::with_capacity(tabs.len());
    for (tab, title) in tabs.iter().zip(&titles) {
        let width = format!(" {title} ").width() as u16;
        ranges.push((x, x.saturating_add(width), tab.id));
        x = x.saturating_add(width + 1);
    }
    viewer.hits.borrow_mut().tabs = Some((area.y, ranges));
    let mut widget = Tabs::new(
        WidgetId::new(1).expect("identificador diferente de zero"),
        "Documentos abertos",
        titles,
    );
    if let Some(index) = tabs.iter().position(|tab| tab.active) {
        widget.select(index);
    }
    widget.draw(area, buffer, &widget_theme(&viewer.theme));
}

fn draw_explorer(viewer: &Viewer, area: Rect, buffer: &mut Buffer) {
    let theme = &viewer.theme;
    let state = &viewer.app.state;
    let Some(explorer) = viewer.interface.explorer() else {
        return;
    };
    let focused = matches!(
        viewer.interface.focus(state),
        Focus::Panel(PanelId::Explorer)
    );
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "surface"));
    buffer.set_style(area, surface);
    let title_style = surface.fg(ui(theme, if focused { "focus" } else { "muted" }));
    let root_name = explorer
        .root()
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| explorer.root().display().to_string());
    put(
        buffer,
        area.x + 1,
        area.y,
        &root_name.to_uppercase(),
        area.width.saturating_sub(2),
        title_style.add_modifier(Modifier::BOLD),
    );

    let rows = explorer.rows(state);
    let height = usize::from(area.height.saturating_sub(1));
    let selected = rows.iter().position(|row| row.selected).unwrap_or(0);
    let top = selected.saturating_sub(height.saturating_sub(1));
    viewer.hits.borrow_mut().explorer = Some((
        Rect::new(
            area.x,
            area.y + 1,
            area.width,
            area.height.saturating_sub(1),
        ),
        top,
    ));
    for (line, row) in rows.iter().skip(top).take(height).enumerate() {
        let y = area.y + 1 + line as u16;
        let mut style = surface;
        if row.open {
            style = style.fg(ui(theme, "primary_action"));
        }
        if row.selected {
            style = style.bg(ui(theme, if focused { "selection" } else { "overlay" }));
            buffer.set_style(Rect::new(area.x, y, area.width, 1), style);
        }
        let mark = match (row.kind, row.expanded) {
            (EntryKind::Directory, true) => "▾ ",
            (EntryKind::Directory, false) => "▸ ",
            (EntryKind::File, _) => "  ",
        };
        let label = format!(
            "{}{mark}{}",
            "  ".repeat(row.depth),
            row.name.to_string_lossy()
        );
        put(
            buffer,
            area.x + 1,
            y,
            &label,
            area.width.saturating_sub(2),
            style,
        );
    }
}

/// Desenha o texto do documento ativo e devolve a posição do cursor na tela.
fn draw_text(viewer: &Viewer, area: Rect, buffer: &mut Buffer) -> Option<(u16, u16)> {
    let theme = &viewer.theme;
    let state = &viewer.app.state;
    let muted = Style::default().fg(ui(theme, "muted"));
    let Some(document) = state.active_document() else {
        let lines = [
            format!(
                "{} {}",
                rte_core::app::IDENTITY.name,
                rte_core::app::IDENTITY.version
            ),
            String::new(),
            "Nenhum documento aberto.".into(),
            "Abra um arquivo com: rte <caminho>".into(),
            String::new(),
            HINT.into(),
        ];
        for (index, line) in lines.iter().enumerate() {
            let y = area.y + 1 + index as u16;
            if y >= area.bottom() {
                break;
            }
            put(
                buffer,
                area.x + 2,
                y,
                line,
                area.width.saturating_sub(4),
                if index == 0 {
                    muted.add_modifier(Modifier::BOLD)
                } else {
                    muted
                },
            );
        }
        viewer
            .viewport
            .set((usize::from(area.height), usize::from(area.width)));
        return None;
    };
    let id = document.id();
    let Some(content) = viewer.texts.get(id) else {
        let message = match document.load_state() {
            LoadState::Loading => "Carregando…",
            LoadState::Failed(_) => "Não foi possível abrir este arquivo.",
            LoadState::Ready => "",
        };
        put(
            buffer,
            area.x + 2,
            area.y + 1,
            message,
            area.width.saturating_sub(4),
            muted,
        );
        return None;
    };

    let editor = &content.editor;
    let text_buffer = editor.buffer();
    let tab_width = editor.options().tab_width;
    let total = text_buffer.len_lines();
    let gutter = if state.modes().is_visible(Region::LineNumbers) {
        total.to_string().len() as u16 + 2
    } else {
        1
    };
    let width = area.width.saturating_sub(gutter);
    viewer
        .viewport
        .set((usize::from(area.height), usize::from(width)));

    let selection = editor.selection();
    let head = selection.head;
    let selected = selection.range();
    let cursor_line = text_buffer.byte_to_line(head);
    let cursor_column = text_buffer.visual_column(head, tab_width);
    let (stored_top, stored_left) = viewer.scroll.get(&id).copied().unwrap_or_default();
    // A rolagem guardada vale como está: movimentos do cursor já a ajustam e a
    // roda do mouse pode levar o texto para longe do cursor.
    let top = stored_top.min(total.saturating_sub(1));
    let left = stored_left;
    viewer.hits.borrow_mut().text = Some(TextHit {
        document: id,
        area: Rect::new(area.x + gutter.min(area.width), area.y, width, area.height),
        gutter_x: area.x,
        top,
        left,
    });

    let selection_style = Style::default().bg(ui(theme, "selection"));
    // Diagnósticos do servidor de linguagem (N.1).
    let diagnostics = viewer.active_diagnostics();
    // Ocorrências da busca nas linhas visíveis (L.1).
    let found = viewer
        .find
        .as_ref()
        .filter(|_| total > top)
        .and_then(|bar| bar.pattern()?.ok())
        .map(|pattern| {
            let last = (top + usize::from(area.height)).min(total) - 1;
            let range = text_buffer.line_range(top).start..text_buffer.line_range(last).end;
            let offset = range.start;
            find::visible_matches(&text_buffer.slice(range), offset, &pattern)
        })
        .unwrap_or_default();
    let current_number = Style::default().fg(ui(theme, "foreground"));
    let rows = usize::from(area.height).min(total - top);
    let highlighted = {
        let mut highlights = viewer.highlights.borrow_mut();
        highlights.retain(|id, _| viewer.texts.get(*id).is_some());
        let path = document.path().map(Path::to_path_buf);
        let entry = highlights.entry(id).or_insert_with(|| {
            (
                path.clone(),
                Highlighter::new(path.as_deref(), &text_buffer.line(0)),
            )
        });
        if entry.0 != path {
            *entry = (
                path.clone(),
                Highlighter::new(path.as_deref(), &text_buffer.line(0)),
            );
        }
        // Sem prazo para alcançar a tela, desenha sem realce e o tique continua.
        entry
            .1
            .spans(text_buffer, top..top + rows, HIGHLIGHT_DRAW_BUDGET)
            .unwrap_or_default()
    };
    for row in 0..area.height {
        let line = top + usize::from(row);
        if line >= total {
            break;
        }
        let y = area.y + row;
        if gutter > 1 {
            let number = format!("{:>width$} ", line + 1, width = usize::from(gutter - 1));
            let style = if line == cursor_line {
                current_number
            } else {
                muted
            };
            put(buffer, area.x, y, &number, gutter, style);
        }
        let start = text_buffer.line_range(line).start;
        let raw = text_buffer.line(line);
        for cell in text::cells(text::strip_line_ending(&raw), tab_width) {
            if cell.column + cell.width <= left {
                continue;
            }
            if cell.column < left {
                continue;
            }
            let column = cell.column - left;
            if column + cell.width > usize::from(width) {
                break;
            }
            let x = area.x + gutter + column as u16;
            let byte = start + cell.byte;
            let mut style = Style::default();
            if let Some(color) = highlighted
                .get(usize::from(row))
                .and_then(|spans| spans.iter().find(|(range, _)| range.contains(&cell.byte)))
                .and_then(|(_, role)| theme.syntax(role.name()))
            {
                style = style.fg(color);
            }
            if let Some(severity) = diagnostics
                .iter()
                .filter(|(range, _)| range.contains(&byte))
                .map(|(_, item)| item.severity)
                .min()
            {
                style = style.add_modifier(Modifier::UNDERLINED);
                match severity {
                    Severity::Error => style = style.fg(ui(theme, "error")),
                    Severity::Warning => style = style.fg(ui(theme, "warning")),
                    Severity::Information | Severity::Hint => {}
                }
            }
            if found.iter().any(|range| range.contains(&byte)) {
                style = style
                    .bg(ui(theme, "overlay"))
                    .add_modifier(Modifier::UNDERLINED);
            }
            if selected.contains(&byte) {
                style = selection_style;
            }
            if cell.text.chars().any(|c| c == text::HIDDEN)
                && raw[cell.byte..].starts_with(|c: char| text::is_hidden(c))
            {
                style = style.fg(ui(theme, "warning"));
            }
            buffer.set_stringn(x, y, &cell.text, cell.width, style);
        }
    }

    let focused = matches!(viewer.interface.focus(state), Focus::Editor);
    let visible_line = cursor_line.checked_sub(top)?;
    let visible_column = cursor_column.checked_sub(left)?;
    (focused && visible_line < usize::from(area.height) && visible_column <= usize::from(width))
        .then(|| {
            (
                area.x + gutter + visible_column as u16,
                area.y + visible_line as u16,
            )
        })
}

fn draw_status(viewer: &Viewer, area: Rect, buffer: &mut Buffer) {
    let theme = &viewer.theme;
    let state = &viewer.app.state;
    let style = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "overlay"));
    buffer.set_style(area, style);
    let items = viewer.interface.status(state, &viewer.app.preferences);
    let mut left: Vec<String> = Vec::new();
    let mut right: Vec<String> = Vec::new();
    for item in items {
        match item.alignment {
            Alignment::Left => left.push(item.text),
            Alignment::Right => right.push(item.text),
        }
    }
    let position = state
        .active()
        .and_then(|id| viewer.texts.get(id))
        .map(|content| {
            let editor = &content.editor;
            let position = editor.buffer().position_of(editor.selection().head);
            format!("Ln {}, Col {}", position.line + 1, position.column + 1)
        });
    if let Some(position) = &position {
        right.insert(0, position.clone());
    }
    if let Some(counts) = viewer.diagnostic_counts() {
        right.insert(0, counts);
    }
    if let Some(language) = state.active().and_then(|id| {
        viewer
            .highlights
            .borrow()
            .get(&id)
            .and_then(|(_, highlighter)| highlighter.language())
    }) {
        right.insert(1.min(right.len()), language.to_owned());
    }
    let left = left.join("  │  ");
    let available = usize::from(area.width).saturating_sub(left.width() + 4);
    // Sem espaço para tudo, a posição do cursor tem prioridade.
    let mut right = right.join("  │  ");
    if right.width() > available {
        right = position.unwrap_or_default();
    }
    let mut right_width = right.width() as u16;
    if right_width + 4 > area.width {
        right_width = 0;
    }
    let left_width = area
        .width
        .saturating_sub(2 + if right_width > 0 { right_width + 2 } else { 0 });
    put(
        buffer,
        area.x + 1,
        area.y,
        &left,
        left_width,
        style.add_modifier(Modifier::BOLD),
    );
    if right_width > 0 {
        put(
            buffer,
            area.right() - right_width - 1,
            area.y,
            &right,
            right_width,
            style,
        );
    }
}

/// Desenha a barra de busca (e a linha de substituição) e devolve a posição
/// do cursor no campo em edição.
fn draw_find(viewer: &Viewer, area: Rect, buffer: &mut Buffer) -> Option<(u16, u16)> {
    let theme = &viewer.theme;
    let bar = viewer.find.as_ref()?;
    let style = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "surface"));
    let muted = style.fg(ui(theme, "muted"));
    buffer.set_style(area, style);
    // Contagem ou erro da expressão à direita da consulta.
    let (status, status_style) = match bar.pattern() {
        Some(Err(error)) => (
            format!("Expressão inválida: {error}"),
            style.fg(ui(theme, "error")),
        ),
        _ => (
            viewer
                .app
                .state
                .active()
                .and_then(|id| {
                    let count = viewer.find_count(id, COUNT_DRAW_BUDGET)?;
                    let selection = viewer.texts.get(id)?.editor.selection().range();
                    let total = count.matches.len();
                    let more = if count.complete() { "" } else { "+" };
                    Some(if total == 0 && count.complete() {
                        "Nenhum resultado".to_owned()
                    } else if let Ok(index) = count.matches.binary_search_by(|found| {
                        (found.start, found.end).cmp(&(selection.start, selection.end))
                    }) {
                        format!("{} de {total}{more}", index + 1)
                    } else {
                        format!("{total}{more} resultados")
                    })
                })
                .unwrap_or_default(),
            muted,
        ),
    };
    let options = [
        ("Aa", bar.options.case_sensitive),
        ("Palavra", bar.options.whole_word),
        (".*", bar.regex),
    ];
    let options_width: u16 = options
        .iter()
        .map(|(name, _)| name.width() as u16 + 3)
        .sum();
    // Rótulos com a mesma largura, para os campos ficarem alinhados.
    let replacing = bar.replace.is_some() && area.height > 1;
    let labels = if replacing {
        ["Buscar:     ", "Substituir: "]
    } else {
        ["Buscar: ", ""]
    };
    let field_x = area.x + 1 + labels[0].width() as u16;
    let mut cursor = None;

    // Linha da consulta: campo, contagem e opções.
    put(
        buffer,
        area.x + 1,
        area.y,
        labels[0],
        area.width.saturating_sub(1),
        muted,
    );
    let status_width = (status.width() as u16).min(area.width / 2);
    let right_width = status_width + 2 + options_width;
    let room = area.right().saturating_sub(field_x + right_width + 1);
    let query = text::tail(&text::sanitize(&bar.query), usize::from(room));
    let query_end = put(
        buffer,
        field_x,
        area.y,
        &query,
        room,
        style.add_modifier(Modifier::BOLD),
    );
    if bar.field == Field::Query || !replacing {
        cursor = (query_end < area.right()).then_some((query_end, area.y));
    }
    let mut x = area.right().saturating_sub(right_width);
    if x > query_end {
        x = put(buffer, x, area.y, &status, status_width, status_style) + 2;
        for (name, on) in options {
            let toggle = if on {
                style
                    .bg(ui(theme, "selection"))
                    .add_modifier(Modifier::BOLD)
            } else {
                muted
            };
            x = put(
                buffer,
                x,
                area.y,
                &format!(" {name} "),
                area.right().saturating_sub(x),
                toggle,
            ) + 1;
        }
    }

    // Linha da substituição, com a ajuda dos atalhos à direita.
    if replacing {
        let y = area.y + 1;
        put(
            buffer,
            area.x + 1,
            y,
            labels[1],
            area.width.saturating_sub(1),
            muted,
        );
        let hint = "Tab troca · Enter substitui · Alt+A todos";
        let hint_width = hint.width() as u16;
        let room = area.right().saturating_sub(field_x + hint_width + 3);
        let replace = bar.replace.as_deref().unwrap_or_default();
        let shown = text::tail(&text::sanitize(replace), usize::from(room));
        let end = put(
            buffer,
            field_x,
            y,
            &shown,
            room,
            style.add_modifier(Modifier::BOLD),
        );
        if bar.field == Field::Replace {
            cursor = (end < area.right()).then_some((end, y));
        }
        let hint_x = area.right().saturating_sub(hint_width + 1);
        if hint_x > end + 1 {
            put(buffer, hint_x, y, hint, hint_width, muted);
        }
    }
    cursor
}

/// Desenha o painel Busca e devolve a posição do cursor na consulta, com o
/// foco nele.
fn draw_search(viewer: &Viewer, area: Rect, buffer: &mut Buffer) -> Option<(u16, u16)> {
    use super::search::Row;
    let theme = &viewer.theme;
    let state = &viewer.app.state;
    let search = &viewer.project_search;
    let focused = matches!(viewer.interface.focus(state), Focus::Panel(PanelId::Search));
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "surface"));
    let muted = surface.fg(ui(theme, "muted"));
    buffer.set_style(area, surface);
    if area.height < 3 || area.width < 8 {
        return None;
    }
    let inner = area.width.saturating_sub(2);
    put(
        buffer,
        area.x + 1,
        area.y,
        "BUSCAR NO PROJETO",
        inner,
        surface
            .fg(ui(theme, if focused { "focus" } else { "muted" }))
            .add_modifier(Modifier::BOLD),
    );
    // Campo da consulta.
    let field = surface.bg(ui(theme, "overlay"));
    let field_area = Rect::new(area.x + 1, area.y + 1, inner, 1);
    buffer.set_style(field_area, field);
    let query = text::tail(
        &text::sanitize(&search.query),
        usize::from(inner.saturating_sub(1)),
    );
    let end = put(
        buffer,
        field_area.x,
        field_area.y,
        &query,
        inner,
        field.add_modifier(Modifier::BOLD),
    );
    use super::search::Field;
    let mut cursor = (focused && search.field == Field::Query && end < field_area.right())
        .then_some((end, field_area.y));
    // Campo da substituição (L.4), quando visível.
    let mut top_y = area.y + 2;
    if let Some(replace) = &search.replace
        && top_y < area.bottom()
    {
        let replace_area = Rect::new(area.x + 1, top_y, inner, 1);
        buffer.set_style(replace_area, field);
        let shown = text::tail(
            &text::sanitize(replace),
            usize::from(inner.saturating_sub(1)),
        );
        let end = if replace.is_empty() && search.field != Field::Replace {
            put(
                buffer,
                replace_area.x,
                top_y,
                "Substituir por…",
                inner,
                field.fg(ui(theme, "muted")),
            )
        } else {
            put(
                buffer,
                replace_area.x,
                top_y,
                &shown,
                inner,
                field.add_modifier(Modifier::BOLD),
            )
        };
        if focused && search.field == Field::Replace && end < replace_area.right() {
            cursor = Some((
                if replace.is_empty() {
                    replace_area.x
                } else {
                    end
                },
                top_y,
            ));
        }
        top_y += 1;
    }
    if top_y >= area.bottom() {
        return cursor;
    }
    // Opções e situação.
    let mut x = area.x + 1;
    for (name, on) in [
        ("Aa", search.options.case_sensitive),
        ("Palavra", search.options.whole_word),
        (".*", search.regex),
    ] {
        let style = if on {
            surface
                .bg(ui(theme, "selection"))
                .add_modifier(Modifier::BOLD)
        } else {
            muted
        };
        x = put(
            buffer,
            x,
            top_y,
            &format!(" {name} "),
            area.right().saturating_sub(x + 1),
            style,
        ) + 1;
    }
    let (lines, files) = search.totals();
    let status = if let Some(error) = &search.error {
        format!("Expressão inválida: {error}")
    } else if search.running.is_some() {
        format!("Buscando… {lines} em {files}")
    } else if let Some(summary) = &search.summary {
        use crate::platform::project_search::Truncated;
        let mut status = match (lines, files) {
            (0, _) => "Nenhum resultado".to_owned(),
            (1, _) => "1 resultado".to_owned(),
            (lines, 1) => format!("{lines} resultados em 1 arquivo"),
            (lines, files) => format!("{lines} resultados em {files} arquivos"),
        };
        match summary.truncated {
            Some(Truncated::Results) => status.push_str(" (limite)"),
            Some(Truncated::Files) => status.push_str(" (limite de arquivos)"),
            None if summary.cancelled => status.push_str(" (cancelada)"),
            None => {}
        }
        if search.replace.is_some() && lines > 0 {
            status.push_str(" · Alt+A substitui");
        }
        status
    } else if search.query.is_empty() {
        "Digite e tecle Enter".to_owned()
    } else {
        "Enter busca".to_owned()
    };
    let status_style = if search.error.is_some() {
        surface.fg(ui(theme, "error"))
    } else {
        muted
    };
    let status_y = top_y + 1;
    if status_y < area.bottom() {
        put(buffer, area.x + 1, status_y, &status, inner, status_style);
    }
    // Lista: arquivos e linhas com resultado.
    let list_y = (status_y + 1).min(area.bottom());
    let list = Rect::new(area.x, list_y, area.width, area.bottom() - list_y);
    let rows = search.rows();
    let height = usize::from(list.height);
    let selected = search.selected.min(rows.len().saturating_sub(1));
    let top = selected.saturating_sub(height.saturating_sub(1));
    viewer.hits.borrow_mut().search = Some((list, top));
    for (offset, row) in rows.iter().skip(top).take(height).enumerate() {
        let y = list.y + offset as u16;
        let mut style = surface;
        if top + offset == selected {
            style = style.bg(ui(theme, if focused { "selection" } else { "overlay" }));
            buffer.set_style(Rect::new(list.x, y, list.width, 1), style);
        }
        match *row {
            Row::File(file) => {
                let path = search.results[file].path.to_string_lossy();
                let count = search.results[file].lines.len();
                let mark = match (&search.replace, search.excluded.contains(&file)) {
                    (None, _) => "",
                    (Some(_), false) => "[x] ",
                    (Some(_), true) => "[ ] ",
                };
                let label = format!("{mark}{path} ({count})");
                put(
                    buffer,
                    list.x + 1,
                    y,
                    &label,
                    inner,
                    style
                        .fg(ui(theme, "primary_action"))
                        .add_modifier(Modifier::BOLD),
                );
            }
            Row::Line(file, line) => {
                let found = &search.results[file].lines[line];
                let number = format!("{:>5} ", found.line + 1);
                let x = put(
                    buffer,
                    list.x + 1,
                    y,
                    &number,
                    inner,
                    style.fg(ui(theme, "muted")),
                );
                // O texto começa perto do primeiro resultado, sem o recuo.
                let first = found.ranges.first().map_or(0, |range| range.start);
                let trimmed = found.text.len() - found.text.trim_start().len();
                let start = if first > 30 {
                    first - 20
                } else {
                    trimmed.min(first)
                };
                let start = (0..=start)
                    .rev()
                    .find(|i| found.text.is_char_boundary(*i))
                    .unwrap_or(0);
                let width = list.right().saturating_sub(x + 1);
                let mut column = x;
                for (index, ch) in found.text[start..].char_indices() {
                    let byte = start + index;
                    let shown = text::sanitize(ch.encode_utf8(&mut [0; 4])).into_owned();
                    let cell = if ch == '\t' { " ".to_owned() } else { shown };
                    let cell_width = cell.width() as u16;
                    if column + cell_width > x + width {
                        break;
                    }
                    let mut cell_style = style;
                    if found.ranges.iter().any(|range| range.contains(&byte)) {
                        cell_style = cell_style.add_modifier(Modifier::BOLD | Modifier::UNDERLINED);
                    }
                    column = put(buffer, column, y, &cell, cell_width, cell_style);
                }
            }
        }
    }
    cursor
}

/// Desenha a paleta sobre o topo da tela e devolve a posição do cursor na
/// consulta.
fn draw_palette(viewer: &Viewer, area: Rect, buffer: &mut Buffer) -> Option<(u16, u16)> {
    let palette = viewer.interface.palette()?;
    let theme = &viewer.theme;
    let results = viewer.palette_results();
    let width = area.width.saturating_sub(4).clamp(10, 90).min(area.width);
    if width < 4 || area.height == 0 {
        return None;
    }
    // Consulta, separador e pelo menos uma linha de resultado ou aviso; em
    // terminais baixos cabem menos linhas.
    let height = (2 + results.len().clamp(1, PALETTE_ROWS) as u16).min(area.height);
    let shown = results
        .len()
        .min(PALETTE_ROWS)
        .min(usize::from(height.saturating_sub(2)));
    let x = area.x + (area.width.saturating_sub(width)) / 2;
    let y = area.y + u16::from(area.height > height + 1);
    let frame = Rect::new(x, y, width, height);
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "overlay"));
    let muted = surface.fg(ui(theme, "muted"));
    buffer.set_style(frame, surface);

    let query = palette.query();
    let prompt = "› ";
    put(buffer, x + 1, y, prompt, 2, muted);
    let typed = put(buffer, x + 3, y, query, width.saturating_sub(4), surface);
    let kind = palette.kind();
    let label = kind.description();
    if usize::from(width) > query.width() + label.width() + 8 {
        let lx = x + width - label.width() as u16 - 1;
        put(buffer, lx, y, label, label.width() as u16, muted);
    }
    if height > 1 {
        let rule = "─".repeat(usize::from(width));
        put(buffer, x, y + 1, &rule, width, muted);
    }

    let first_row = y + 2;
    let top = if results.is_empty() {
        0
    } else {
        let selected = palette.selected().min(results.len() - 1);
        selected.saturating_sub(shown.saturating_sub(1))
    };
    viewer.hits.borrow_mut().palette = Some(PaletteHit {
        frame,
        first_row,
        top,
        shown: if results.is_empty() { 0 } else { shown },
    });
    if results.is_empty() {
        let symbols;
        let text = if kind.is_external() {
            symbols = viewer.symbols_empty_text();
            symbols.as_str()
        } else if kind.is_supported() {
            "Nenhum resultado."
        } else {
            "Ainda indisponível: depende da biblioteca de busca."
        };
        if first_row < frame.bottom() {
            put(
                buffer,
                x + 2,
                first_row,
                text,
                width.saturating_sub(4),
                muted,
            );
        }
    } else {
        let selected = palette.selected().min(results.len() - 1);
        let top = selected.saturating_sub(shown.saturating_sub(1));
        let highlight = surface.bg(ui(theme, "selection"));
        for (row, item) in results.iter().enumerate().skip(top).take(shown) {
            let line_y = first_row + (row - top) as u16;
            if line_y >= frame.bottom() {
                break;
            }
            let (style, detail_style) = if row == selected {
                buffer.set_style(Rect::new(x, line_y, width, 1), highlight);
                (
                    highlight.add_modifier(Modifier::BOLD),
                    highlight.fg(ui(theme, "muted")),
                )
            } else {
                (surface, muted)
            };
            let inner = width.saturating_sub(4);
            let end = put(buffer, x + 2, line_y, &item.label, inner, style);
            let detail = text::sanitize(&item.detail);
            let room = (x + 2 + inner).saturating_sub(end + 2);
            if !detail.is_empty() && room > 3 {
                let detail_width = (detail.width() as u16).min(room);
                put(
                    buffer,
                    x + 2 + inner - detail_width,
                    line_y,
                    &detail,
                    detail_width,
                    detail_style,
                );
            }
        }
    }
    Some((typed.min(x + width - 1), y))
}

/// Caixa do hover (N.2): abaixo da linha do cursor, ou acima se não couber,
/// com até [`HOVER_LINES`] linhas quebradas na largura.
fn draw_hover(viewer: &Viewer, area: Rect, cursor: (u16, u16), buffer: &mut Buffer) {
    let Some(hover) = &viewer.hover else {
        return;
    };
    if viewer.app.state.active() != Some(hover.document) || area.width < 12 || area.height < 4 {
        return;
    }
    let theme = &viewer.theme;
    let inner = usize::from(area.width.min(82) - 4);
    let mut lines: Vec<String> = Vec::new();
    // As quebras de linha separam antes: `sanitize` as trocaria por marcas.
    for line in hover.text.lines() {
        let line = line.replace('\t', "    ");
        lines.extend(hard_wrap(&text::sanitize(&line), inner));
    }
    let longest = lines.iter().map(|line| line.width()).max().unwrap_or(0);
    let max_rows = usize::from(area.height - 2).min(HOVER_LINES);
    if lines.len() > max_rows {
        lines.truncate(max_rows);
        if let Some(last) = lines.last_mut() {
            *last = "…".into();
        }
    }
    let width = (longest.min(inner) + 4) as u16;
    let height = lines.len() as u16 + 2;
    let (x, y) = cursor;
    let below = y + 1;
    let top = if below + height <= area.bottom() {
        below
    } else {
        y.saturating_sub(height).max(area.y)
    };
    let left = x.min(area.right().saturating_sub(width)).max(area.x);
    let rect = Rect::new(left, top, width, height);
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "surface"));
    buffer.set_style(rect, surface);
    ratatui::widgets::Widget::render(
        ratatui::widgets::Block::bordered()
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(surface.fg(ui(theme, "border"))),
        rect,
        buffer,
    );
    for (row, line) in lines.iter().enumerate() {
        put(
            buffer,
            rect.x + 2,
            rect.y + 1 + row as u16,
            line,
            width - 4,
            surface,
        );
    }
}

/// Lista de sugestões sob o cursor (acima dele se não couber).
fn draw_completion(viewer: &Viewer, area: Rect, cursor: (u16, u16), buffer: &mut Buffer) {
    let Some(menu) = &viewer.completion else {
        return;
    };
    if viewer.app.state.active() != Some(menu.document) || area.width < 16 || area.height < 3 {
        return;
    }
    let theme = &viewer.theme;
    let rows = menu
        .shown
        .len()
        .min(COMPLETION_ROWS)
        .min(usize::from(area.height - 2));
    let visible = menu.scroll..(menu.scroll + rows).min(menu.shown.len());
    let line = |row: usize| {
        let item = menu.item(row);
        let kind = item.kind.unwrap_or("");
        let label = text::sanitize(&item.label);
        let detail = item
            .detail
            .as_deref()
            .filter(|detail| *detail != item.label)
            .map(text::sanitize)
            .unwrap_or_default();
        (kind, label, detail)
    };
    let kind_width = visible
        .clone()
        .map(|row| line(row).0.width())
        .max()
        .unwrap_or(0);
    let longest = visible
        .clone()
        .map(|row| {
            let (_, label, detail) = line(row);
            let detail = if detail.is_empty() {
                0
            } else {
                detail.width() + 2
            };
            kind_width + 1 + label.width() + detail
        })
        .max()
        .unwrap_or(0);
    let width = (longest + 4).clamp(16, 72).min(usize::from(area.width)) as u16;
    let height = visible.len() as u16 + 2;
    let (x, y) = cursor;
    let top = if y + 1 + height <= area.bottom() {
        y + 1
    } else {
        y.saturating_sub(height).max(area.y)
    };
    let left = x.min(area.right().saturating_sub(width)).max(area.x);
    let rect = Rect::new(left, top, width, height);
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "surface"));
    buffer.set_style(rect, surface);
    let title = if menu.shown.len() > rows {
        format!(" {}/{} ", menu.selected + 1, menu.shown.len())
    } else {
        String::new()
    };
    ratatui::widgets::Widget::render(
        ratatui::widgets::Block::bordered()
            .border_type(ratatui::widgets::BorderType::Rounded)
            .border_style(surface.fg(ui(theme, "border")))
            .title_bottom(ratatui::text::Line::from(title).right_aligned()),
        rect,
        buffer,
    );
    let inner = width - 4;
    for (offset, row) in visible.enumerate() {
        let (kind, label, detail) = line(row);
        let y = rect.y + 1 + offset as u16;
        let style = if row == menu.selected {
            surface.bg(ui(theme, "selection"))
        } else {
            surface
        };
        buffer.set_style(Rect::new(rect.x + 1, y, width - 2, 1), style);
        let mut x = rect.x + 2;
        let end = rect.x + 2 + inner;
        x = put(
            buffer,
            x,
            y,
            &format!("{kind:<kind_width$} "),
            end - x,
            style.fg(ui(theme, "muted")),
        );
        x = put(buffer, x, y, &label, end.saturating_sub(x), style);
        if !detail.is_empty() && x + 2 < end {
            put(
                buffer,
                x + 2,
                y,
                &detail,
                end - x - 2,
                style.fg(ui(theme, "muted")),
            );
        }
    }
}

/// Quebra uma linha em pedaços de no máximo `width` colunas, sem juntar
/// espaços (o código mantém o recuo).
fn hard_wrap(line: &str, width: usize) -> Vec<String> {
    let mut pieces = vec![String::new()];
    let mut used = 0;
    for ch in line.chars() {
        let w = ch.width().unwrap_or(0);
        if used + w > width && used > 0 {
            pieces.push(String::new());
            used = 0;
        }
        pieces.last_mut().unwrap().push(ch);
        used += w;
    }
    pieces
}

/// Quebra `text` em linhas de no máximo `width` colunas, por palavras.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let needed = if line.is_empty() {
            word.width()
        } else {
            line.width() + 1 + word.width()
        };
        if needed > width && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// Desenha o diálogo no meio da tela e devolve a posição do cursor no campo
/// de texto, quando há um.
fn draw_dialog(
    theme: &Theme,
    dialog: &DialogView,
    area: Rect,
    buffer: &mut Buffer,
) -> (Option<(u16, u16)>, Vec<Rect>) {
    let width = area.width.min(64);
    let mut hits = Vec::new();
    if width < 8 || area.height < 3 {
        return (None, hits);
    }
    let inner = width.saturating_sub(4);
    let message = wrap(&text::sanitize(&dialog.message), usize::from(inner));
    let error = dialog
        .error
        .as_deref()
        .map(|error| wrap(&text::sanitize(error), usize::from(inner)))
        .unwrap_or_default();
    // Bordas (o título fica na de cima), mensagem, campo, erro, linha em
    // branco e botões.
    let wanted = 2 + message.len() + usize::from(dialog.input.is_some()) + error.len() + 1 + 1;
    let height = (wanted as u16).min(area.height);
    let x = area.x + (area.width - width) / 2;
    let y = area.y + (area.height - height) / 2;
    let frame = Rect::new(x, y, width, height);
    let surface = Style::default()
        .fg(ui(theme, "foreground"))
        .bg(ui(theme, "overlay"));
    let muted = surface.fg(ui(theme, "muted"));
    buffer.set_style(frame, surface);
    // Bordas.
    let horizontal = "─".repeat(usize::from(width.saturating_sub(2)));
    put(buffer, x, y, &format!("╭{horizontal}╮"), width, muted);
    let bottom = y + height - 1;
    put(buffer, x, bottom, &format!("╰{horizontal}╯"), width, muted);
    for row in y + 1..bottom {
        put(buffer, x, row, "│", 1, muted);
        put(buffer, x + width - 1, row, "│", 1, muted);
    }
    let title = format!(" {} ", text::sanitize(&dialog.title));
    put(
        buffer,
        x + 2,
        y,
        &title,
        width.saturating_sub(4),
        surface.add_modifier(Modifier::BOLD),
    );

    let mut row = y + 1;
    let fits = |row: u16| row < bottom;
    for line in &message {
        if !fits(row) {
            break;
        }
        put(buffer, x + 2, row, line, inner, surface);
        row += 1;
    }
    let mut cursor = None;
    if let Some(input) = &dialog.input
        && fits(row)
    {
        let field = surface.bg(ui(theme, "surface"));
        buffer.set_style(Rect::new(x + 2, row, inner, 1), field);
        // Campo longo mostra o fim do que foi digitado.
        let shown = text::sanitize(input);
        let room = usize::from(inner.saturating_sub(1));
        let skip = shown.width().saturating_sub(room);
        let tail: String = {
            let mut taken = 0;
            shown
                .chars()
                .skip_while(|ch| {
                    let skip_it = taken < skip;
                    taken += ch.width().unwrap_or(0);
                    skip_it
                })
                .collect()
        };
        let end = put(buffer, x + 2, row, &tail, inner, field);
        cursor = Some((end.min(x + 2 + inner - 1), row));
        row += 1;
    }
    for line in &error {
        if !fits(row) {
            break;
        }
        put(
            buffer,
            x + 2,
            row,
            line,
            inner,
            surface.fg(ui(theme, "error")),
        );
        row += 1;
    }
    // Botões alinhados à direita, na última linha antes da borda.
    let buttons_row = bottom.saturating_sub(1).max(y + 1);
    if buttons_row < bottom {
        let labels: Vec<String> = dialog
            .buttons
            .iter()
            .map(|label| format!("[ {label} ]"))
            .collect();
        let total: usize = labels.iter().map(|label| label.width() + 2).sum::<usize>() - 2;
        let mut bx = (x + 2).max((x + width - 2).saturating_sub(total as u16));
        for (index, label) in labels.iter().enumerate() {
            let mut style = surface;
            if dialog.destructive == Some(index) {
                style = style.fg(ui(theme, "warning"));
            }
            if index == dialog.selected {
                style = style
                    .bg(ui(theme, "selection"))
                    .add_modifier(Modifier::BOLD);
            }
            let room = (x + width - 1).saturating_sub(bx);
            let end = put(buffer, bx, buttons_row, label, room, style);
            hits.push(Rect::new(bx, buttons_row, end.saturating_sub(bx), 1));
            bx = end + 2;
        }
    }
    (cursor, hits)
}
