//! Mouse e área de transferência da TUI (K.10 e K.11).
//!
//! O desenho guarda onde ficou cada coisa clicável ([`Hits`]): o texto, as
//! abas, as linhas do explorador e os botões do diálogo. O clique usa essa
//! geometria do último desenho, que é o que o usuário está vendo.
//!
//! Copiar guarda o texto num registro interno, que Ctrl+V cola, e o envia ao
//! terminal pela sequência OSC 52, que muitos terminais repassam à área de
//! transferência do sistema. Colar do terminal (Ctrl+Shift+V ou o botão do
//! meio, conforme o terminal) chega como `Paste` com o texto inteiro.

use super::{Viewer, dialog::Modal};
use ratatui::layout::Rect;
use rats_input::{Button, Modifiers, Mouse};
use rte_core::{
    app::DocumentId,
    ui::{Focus, PanelId},
};
use rte_text::Selection;
use std::io::Write;

/// Maior texto enviado ao terminal por OSC 52. Terminais e multiplexadores
/// costumam recusar sequências maiores; acima disso o texto fica só no
/// registro interno.
pub(crate) const OSC52_LIMIT: usize = 74_000;

/// Geometria clicável do último desenho.
#[derive(Debug, Clone, Default)]
pub(crate) struct Hits {
    pub text: Option<TextHit>,
    /// Linha das abas e o intervalo de colunas de cada uma.
    pub tabs: Option<(u16, Vec<TabHit>)>,
    /// Área do explorador (sem o título) e o índice da primeira linha mostrada.
    pub explorer: Option<(Rect, usize)>,
    /// Botões do diálogo aberto.
    pub buttons: Vec<Rect>,
    /// Caixa da paleta aberta e os resultados mostrados nela.
    pub palette: Option<PaletteHit>,
}

/// Onde a paleta foi desenhada.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PaletteHit {
    pub frame: Rect,
    /// Linha do primeiro resultado mostrado.
    pub first_row: u16,
    /// Índice do primeiro resultado mostrado.
    pub top: usize,
    /// Quantos resultados aparecem.
    pub shown: usize,
}

/// Colunas `[início, fim)` de uma aba e o documento dela.
pub(crate) type TabHit = (u16, u16, DocumentId);

/// Onde o texto do documento ativo foi desenhado.
#[derive(Debug, Clone, Copy)]
pub(crate) struct TextHit {
    pub document: DocumentId,
    /// Área do texto, sem a numeração.
    pub area: Rect,
    /// Coluna onde começa a numeração (igual a `area.x` sem ela).
    pub gutter_x: u16,
    pub top: usize,
    pub left: usize,
}

fn inside(area: Rect, column: u16, row: u16) -> bool {
    column >= area.x && column < area.right() && row >= area.y && row < area.bottom()
}

/// Sequência OSC 52 que pede ao terminal para copiar `text`.
pub(crate) fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            chunk.get(1).copied().unwrap_or(0),
            chunk.get(2).copied().unwrap_or(0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                out.push(TABLE[((n >> shift) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

impl Viewer {
    /// Evento do mouse. Rolar continua no `handle`.
    pub(super) fn mouse(&mut self, action: Mouse, column: u16, row: u16, modifiers: Modifiers) {
        match action {
            Mouse::Press(Button::Left) => self.press_at(column, row, modifiers.shift),
            Mouse::Drag(Button::Left) => self.drag_to(column, row),
            Mouse::Release(Button::Left) => self.dragging = None,
            _ => {}
        }
    }

    fn press_at(&mut self, column: u16, row: u16, extend: bool) {
        self.message = None;
        let hits = self.hits.borrow().clone();
        // Com um diálogo aberto, só os botões dele respondem.
        if self.dialog.is_some() {
            if let Some(index) = hits
                .buttons
                .iter()
                .position(|button| inside(*button, column, row))
                && let Some(dialog) = self.dialog.as_mut()
            {
                dialog.selected = index;
                self.press(index);
            }
            return;
        }
        if self.interface.palette().is_some() {
            // Clicar num resultado o escolhe; fora da paleta, ela fecha.
            match hits.palette {
                Some(palette) if inside(palette.frame, column, row) => {
                    // Só linhas com resultado visível escolhem algo.
                    if let Some(offset) = row.checked_sub(palette.first_row)
                        && usize::from(offset) < palette.shown
                    {
                        self.pick_palette(palette.top + usize::from(offset));
                    }
                }
                _ => self.interface.close_palette(),
            }
            return;
        }
        if let Some((tabs_row, tabs)) = &hits.tabs
            && row == *tabs_row
        {
            if let Some((_, _, id)) = tabs
                .iter()
                .find(|(start, end, _)| column >= *start && column < *end)
            {
                let id = *id;
                if self.app.state.activate(id).is_ok() {
                    self.interface.focus_editor();
                }
            }
            return;
        }
        if let Some((area, top)) = hits.explorer
            && inside(area, column, row)
        {
            self.click_explorer(top + usize::from(row - area.y));
            return;
        }
        // A numeração também conta: clicar nela leva ao começo da linha.
        if let Some(text) = hits.text
            && inside(
                Rect {
                    x: text.gutter_x,
                    width: text.area.right() - text.gutter_x,
                    ..text.area
                },
                column,
                row,
            )
        {
            self.interface.focus_editor();
            let Some(byte) = self.byte_at(&text, column.max(text.area.x), row) else {
                return;
            };
            let Some(current) = self.texts.get(text.document) else {
                return;
            };
            let anchor = if extend {
                current.editor.selection().anchor
            } else {
                byte
            };
            self.select(text.document, Selection::new(anchor, byte));
            self.dragging = Some((text.document, anchor));
        }
    }

    /// Arrastar estende a seleção desde onde o botão foi apertado. Passar da
    /// borda de cima ou de baixo rola o texto uma linha.
    fn drag_to(&mut self, column: u16, row: u16) {
        let Some((document, anchor)) = self.dragging else {
            return;
        };
        let Some(text) = self.hits.borrow().text else {
            return;
        };
        if text.document != document {
            self.dragging = None;
            return;
        }
        let (row, scroll) = if row < text.area.y {
            (text.area.y, -1)
        } else if row >= text.area.bottom() {
            (text.area.bottom().saturating_sub(1), 1)
        } else {
            (row, 0)
        };
        let mut target = text;
        let total = self
            .texts
            .get(document)
            .map_or(0, |content| content.editor.buffer().len_lines());
        // Rola só enquanto há texto além da borda: nunca para depois do fim.
        let room_below = text.top + usize::from(text.area.height) < total;
        if scroll < 0 && text.top > 0 || scroll > 0 && room_below {
            self.scroll_by(scroll);
            target.top = self.scroll.get(&document).map_or(text.top, |(top, _)| *top);
        }
        let column = column.max(text.area.x);
        let Some(byte) = self.byte_at(&target, column, row) else {
            return;
        };
        self.select(document, Selection::new(anchor, byte));
    }

    fn select(&mut self, document: DocumentId, selection: Selection) {
        let _ = self.texts.edit(&mut self.app.state, document, |editor| {
            editor.set_selection(selection)
        });
    }

    /// Byte do texto sob a célula `(column, row)`: a coluna visual vira o
    /// grafema que a ocupa; depois do fim da linha, o fim da linha.
    fn byte_at(&self, text: &TextHit, column: u16, row: u16) -> Option<usize> {
        let content = self.texts.get(text.document)?;
        let buffer = content.editor.buffer();
        let total = buffer.len_lines();
        let line = (text.top + usize::from(row.saturating_sub(text.area.y))).min(total - 1);
        let visual = text.left + usize::from(column.saturating_sub(text.area.x));
        let start = buffer.line_range(line).start;
        let raw = buffer.line(line);
        let content_line = super::text::strip_line_ending(&raw);
        let tab_width = content.editor.options().tab_width;
        let cells = super::text::cells(content_line, tab_width);
        // Clicar na metade direita de um caractere largo ou de uma tabulação
        // põe o cursor depois dele.
        let byte = cells
            .iter()
            .find(|cell| visual < cell.column + cell.width.div_ceil(2).max(1))
            .map_or(content_line.len(), |cell| cell.byte);
        Some(start + byte)
    }

    fn click_explorer(&mut self, index: usize) {
        let state = &mut self.app.state;
        if self.interface.focus(state) != Focus::Panel(PanelId::Explorer)
            && self
                .interface
                .focus_panel(PanelId::Explorer, state)
                .is_err()
        {
            return;
        }
        let rows = match self.interface.explorer() {
            Some(explorer) => explorer.rows(&self.app.state),
            None => return,
        };
        if index >= rows.len() {
            return;
        }
        let current = rows.iter().position(|row| row.selected);
        if let Some(explorer) = self.interface.explorer_mut() {
            let current = current.unwrap_or_else(|| {
                // Sem seleção, mover vai para a primeira linha.
                explorer.move_selection(0);
                0
            });
            explorer.move_selection(index as isize - current as isize);
        }
        self.explorer_enter();
    }

    // --- Área de transferência (K.11) ---

    /// Copia a seleção do documento ativo. Sem seleção, não faz nada.
    pub(super) fn copy(&mut self) -> bool {
        if self.explorer_focused() {
            return false;
        }
        let Some(text) = self
            .app
            .state
            .active()
            .and_then(|id| self.texts.get(id))
            .map(|content| content.editor.selected_text())
        else {
            return false;
        };
        if text.is_empty() {
            self.message = Some("Nada selecionado.".into());
            return false;
        }
        if text.len() > OSC52_LIMIT {
            self.message =
                Some("Seleção grande demais para o terminal: copiada só dentro do editor.".into());
        } else if self.osc52 {
            let mut out = std::io::stdout();
            let _ = out
                .write_all(osc52(&text).as_bytes())
                .and_then(|()| out.flush());
        }
        self.clipboard = Some(text);
        true
    }

    pub(super) fn cut(&mut self) {
        if self.copy() {
            self.edit(super::keys::Edit::Backspace);
        }
    }

    /// Ctrl+V: cola o que foi copiado no editor.
    pub(super) fn paste_internal(&mut self) {
        match self.clipboard.clone() {
            Some(text) => self.paste(text),
            None => {
                self.message = Some(
                    "Nada copiado no editor. Para colar do sistema, use o colar do terminal (em geral Ctrl+Shift+V).".into(),
                );
            }
        }
    }

    /// Texto colado: vai para o campo do diálogo, a consulta da paleta ou o
    /// documento ativo. Campos de uma linha recebem só a primeira linha.
    pub(super) fn paste(&mut self, text: String) {
        let first_line = || {
            // Terminais mandam a quebra de linha colada como \r, \n ou \r\n.
            text.split(['\r', '\n'])
                .next()
                .unwrap_or_default()
                .chars()
                .filter(|ch| !ch.is_control())
                .collect::<String>()
        };
        if let Some(dialog) = self.dialog.as_mut() {
            if let Modal::SaveAs { input, error, .. } = &mut dialog.kind {
                input.push_str(&first_line());
                *error = None;
            }
            return;
        }
        if let Some(palette) = self.interface.palette_mut() {
            let query = format!("{}{}", palette.query(), first_line());
            palette.set_query(query);
            return;
        }
        if self.explorer_focused() {
            self.interface.focus_editor();
        }
        let Some(id) = self.app.state.active() else {
            return;
        };
        let result = self
            .texts
            .edit(&mut self.app.state, id, |editor| editor.paste(&text));
        if let Err(error) = result {
            self.message = Some(self.describe(&error));
        }
        self.follow_cursor(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_base64() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64("olá".as_bytes()), "b2zDoQ==");
        assert_eq!(osc52("a"), "\x1b]52;c;YQ==\x07");
    }
}
