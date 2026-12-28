//! Desenho do visualizador (K.03, K.04, K.07 a K.09).

use super::{HIGHLIGHT_DRAW_BUDGET, PALETTE_ROWS, Viewer, keys::HINT, text};
use crate::highlight::Highlighter;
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
use unicode_width::UnicodeWidthStr;

/// Largura do explorador em colunas.
pub const EXPLORER_WIDTH: u16 = 30;

fn ui(theme: &Theme, role: &str) -> Color {
    theme
        .ui(role)
        .or_else(|| theme.ui("foreground"))
        .unwrap_or(Color::Reset)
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

    let explorer_visible = viewer.interface.explorer().is_some()
        && viewer
            .interface
            .visible_panels(state)
            .contains(&PanelId::Explorer)
        && explorer_fits(body.width);
    viewer.body_width.set(body.width);
    let [explorer_area, text_area] = Layout::horizontal([
        Constraint::Length(if explorer_visible { EXPLORER_WIDTH } else { 0 }),
        Constraint::Fill(1),
    ])
    .areas(body);

    if show_tabs {
        draw_tabs(viewer, &tabs, tabs_area, buffer);
    }
    if explorer_visible {
        draw_explorer(viewer, explorer_area, buffer);
    }
    let cursor = draw_text(viewer, text_area, buffer);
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
    viewer.depth.adapt_buffer(buffer);
    // Com a pergunta aberta, o cursor fica no fim do que foi digitado.
    let cursor = match &viewer.prompt {
        _ if palette_cursor.is_some() => palette_cursor,
        Some(prompt) => {
            let typed = text::sanitize(&format!("{}{}", prompt.label, prompt.input)).width() as u16;
            Some((
                (notice_area.x + 1 + typed).min(notice_area.right().saturating_sub(1)),
                notice_area.y,
            ))
        }
        None => cursor,
    };
    if let Some(position) = cursor {
        frame.set_cursor_position(position);
    }
}

/// Aviso mais importante: confirmação pendente, mensagem do último atalho ou a
/// notificação mais recente.
fn notice(viewer: &Viewer) -> Option<(String, Level)> {
    if let Some(prompt) = &viewer.prompt {
        // O aviso da pergunta (arquivo existente, caminho recusado) vem depois
        // do texto digitado, para o cursor continuar no fim dele.
        return Some(match &viewer.message {
            Some(message) => (
                format!("{}{}   {message}", prompt.label, prompt.input),
                Level::Warning,
            ),
            None => (format!("{}{}", prompt.label, prompt.input), Level::Info),
        });
    }
    if let Some(message) = &viewer.message {
        let level = if viewer.pending.is_some() {
            Level::Warning
        } else {
            Level::Info
        };
        return Some((message.clone(), level));
    }
    viewer
        .interface
        .notifications()
        .items()
        .last()
        .map(|notification| (notification.message.clone(), notification.level))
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
        .collect();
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

    let selection_style = Style::default().bg(ui(theme, "selection"));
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
    if results.is_empty() {
        let text = if kind.is_supported() {
            "Nenhum resultado."
        } else {
            "Ainda indisponível: depende das bibliotecas de símbolos e busca."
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
