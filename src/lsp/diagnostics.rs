//! Diagnósticos vindos dos servidores e conversão de posições (N.1).
//!
//! O LSP conta colunas em unidades de código UTF-16, a menos que o servidor
//! aceite UTF-8 na inicialização; o `rte-text` conta bytes. Os diagnósticos
//! guardam a posição como o servidor mandou e são convertidos contra o texto
//! atual ao desenhar, então uma edição feita depois só desloca o trecho até o
//! servidor mandar a lista nova.

use rte_text::Buffer;
use serde_json::Value;
use std::{ops::Range, path::PathBuf};

/// Unidade das colunas negociada com o servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Encoding {
    Utf8,
    #[default]
    Utf16,
}

impl Encoding {
    /// Valor de `capabilities.positionEncoding` na resposta do servidor.
    pub fn negotiated(capabilities: &Value) -> Self {
        match capabilities.get("positionEncoding").and_then(Value::as_str) {
            Some("utf-8") => Self::Utf8,
            _ => Self::Utf16,
        }
    }
}

/// Gravidade, na ordem do protocolo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    Error,
    Warning,
    Information,
    Hint,
}

/// Posição como o servidor mandou.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct LspPosition {
    pub line: u32,
    pub character: u32,
}

impl LspPosition {
    pub(crate) fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            line: u32::try_from(value.get("line")?.as_u64()?).ok()?,
            character: u32::try_from(value.get("character")?.as_u64()?).ok()?,
        })
    }

    /// Posição de um byte no texto, na unidade negociada.
    pub fn from_byte(buffer: &Buffer, byte: usize, encoding: Encoding) -> Self {
        let byte = buffer.floor_char_boundary(byte);
        let line = buffer.byte_to_line(byte);
        let start = buffer.line_range(line).start;
        let before = buffer.slice(start..byte);
        let character = match encoding {
            Encoding::Utf8 => before.len(),
            Encoding::Utf16 => before.encode_utf16().count(),
        };
        Self {
            line: u32::try_from(line).unwrap_or(u32::MAX),
            character: u32::try_from(character).unwrap_or(u32::MAX),
        }
    }

    /// Byte no texto. Colunas além do fim param no fim da linha, linhas além
    /// da última, no fim do texto, e uma coluna no meio de um caractere, no
    /// começo dele.
    pub fn to_byte(self, buffer: &Buffer, encoding: Encoding) -> usize {
        let line = self.line as usize;
        if line >= buffer.len_lines() {
            return buffer.len_bytes();
        }
        let range = buffer.line_range(line);
        let text = buffer.slice(range.clone());
        let wanted = self.character as usize;
        let mut units = 0;
        for (offset, ch) in text.char_indices() {
            let width = match encoding {
                Encoding::Utf8 => ch.len_utf8(),
                Encoding::Utf16 => ch.len_utf16(),
            };
            if units + width > wanted {
                return range.start + offset;
            }
            units += width;
        }
        range.end
    }
}

/// Um diagnóstico de um arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub start: LspPosition,
    pub end: LspPosition,
    pub severity: Severity,
    pub message: String,
    /// Quem gerou, como `rustc` ou `clippy`.
    pub source: Option<String>,
}

impl Diagnostic {
    fn parse(value: &Value) -> Option<Self> {
        let range = value.get("range")?;
        let severity = match value.get("severity").and_then(Value::as_u64) {
            Some(2) => Severity::Warning,
            Some(3) => Severity::Information,
            Some(4) => Severity::Hint,
            // Sem gravidade, o cliente decide: tratada como erro.
            _ => Severity::Error,
        };
        Some(Self {
            start: LspPosition::parse(range.get("start")?)?,
            end: LspPosition::parse(range.get("end")?)?,
            severity,
            message: value.get("message")?.as_str()?.to_owned(),
            source: value
                .get("source")
                .and_then(Value::as_str)
                .map(str::to_owned),
        })
    }

    /// Bytes do trecho no texto atual. Um trecho vazio vira o caractere da
    /// posição, para aparecer na tela.
    pub fn bytes(&self, buffer: &Buffer, encoding: Encoding) -> Range<usize> {
        let start = self.start.to_byte(buffer, encoding);
        let end = self.end.to_byte(buffer, encoding).max(start);
        if end > start {
            return start..end;
        }
        let line_end = buffer.line_range(buffer.byte_to_line(start)).end;
        let next = buffer.slice(start..line_end).chars().next();
        start..start + next.map_or(0, char::len_utf8)
    }

    /// Texto curto para a barra de avisos.
    pub fn summary(&self) -> String {
        let message = self.message.lines().next().unwrap_or_default();
        match &self.source {
            Some(source) => format!("{source}: {message}"),
            None => message.to_owned(),
        }
    }
}

/// Lê `textDocument/publishDiagnostics`: o caminho e a lista, já em ordem.
pub fn parse_publish(params: &Value) -> Option<(PathBuf, Vec<Diagnostic>)> {
    let path = super::uri::to_path(params.get("uri")?.as_str()?)?;
    let mut diagnostics: Vec<Diagnostic> = params
        .get("diagnostics")?
        .as_array()?
        .iter()
        .filter_map(Diagnostic::parse)
        .collect();
    diagnostics.sort_by_key(|diagnostic| (diagnostic.start, diagnostic.severity));
    Some((path, diagnostics))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn buffer(text: &str) -> Buffer {
        Buffer::from_text(text, rte_text::LineEnding::Lf)
    }

    #[test]
    fn converts_columns_in_both_encodings() {
        // "é" ocupa 2 bytes e 1 unidade UTF-16; "😀", 4 bytes e 2 unidades.
        let text = buffer("aé😀b\nfim");
        let at = |character, encoding| LspPosition { line: 0, character }.to_byte(&text, encoding);
        assert_eq!(at(2, Encoding::Utf16), 3);
        assert_eq!(at(4, Encoding::Utf16), 7);
        assert_eq!(at(3, Encoding::Utf16), 3, "metade de um par fica no começo");
        assert_eq!(at(7, Encoding::Utf8), 7);
        assert_eq!(
            at(99, Encoding::Utf16),
            8,
            "além do fim para no fim da linha"
        );
        for byte in [0, 1, 3, 7, 8] {
            for encoding in [Encoding::Utf8, Encoding::Utf16] {
                let position = LspPosition::from_byte(&text, byte, encoding);
                assert_eq!(
                    position.to_byte(&text, encoding),
                    byte,
                    "{byte} {encoding:?}"
                );
            }
        }
        assert_eq!(
            LspPosition::from_byte(&text, 10, Encoding::Utf16),
            LspPosition {
                line: 1,
                character: 1
            }
        );
        let beyond = LspPosition {
            line: 9,
            character: 0,
        }
        .to_byte(&text, Encoding::Utf8);
        assert_eq!(beyond, text.len_bytes());
    }

    #[test]
    fn reads_published_diagnostics_in_order() {
        let params = json!({
            "uri": "file:///tmp/proj/src/m%C3%A9.rs",
            "diagnostics": [
                { "range": { "start": { "line": 2, "character": 0 }, "end": { "line": 2, "character": 3 } },
                  "severity": 2, "message": "variável sem uso\nmais detalhes", "source": "rustc" },
                { "range": { "start": { "line": 0, "character": 1 }, "end": { "line": 0, "character": 1 } },
                  "message": "erro" },
                { "range": {}, "message": "sem posição" }
            ]
        });
        let (path, diagnostics) = parse_publish(&params).unwrap();
        assert_eq!(path, PathBuf::from("/tmp/proj/src/mé.rs"));
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].severity, Severity::Error);
        assert_eq!(diagnostics[1].summary(), "rustc: variável sem uso");
        let text = buffer("xyz\n\nabc");
        assert_eq!(diagnostics[0].bytes(&text, Encoding::Utf16), 1..2);
        assert_eq!(diagnostics[1].bytes(&text, Encoding::Utf16), 5..8);
    }

    #[test]
    fn negotiates_utf8_only_when_offered() {
        assert_eq!(
            Encoding::negotiated(&json!({ "positionEncoding": "utf-8" })),
            Encoding::Utf8
        );
        assert_eq!(
            Encoding::negotiated(&json!({ "positionEncoding": "utf-32" })),
            Encoding::Utf16
        );
        assert_eq!(Encoding::negotiated(&json!({})), Encoding::Utf16);
    }
}
