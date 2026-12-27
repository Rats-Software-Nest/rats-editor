//! Interpretação dos bytes de um arquivo como texto (decisão 4 do plano).
//!
//! O editor edita UTF-8, com ou sem BOM. Um arquivo com bytes que não são UTF-8
//! abre somente para leitura: os bytes inválidos aparecem como `\u{FFFD}` e o
//! arquivo não pode ser salvo por cima, para não ser corrompido. Converter
//! outras codificações fica para uma etapa própria.

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// Texto obtido de um arquivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decoded {
    pub text: String,
    /// O arquivo começa com a marca de ordem de bytes do UTF-8; ela é removida
    /// do texto e recolocada por [`encode`].
    pub bom: bool,
    /// Havia bytes que não são UTF-8; o documento deve abrir somente leitura.
    pub lossy: bool,
}

impl Decoded {
    /// O conteúdo pode ser editado e salvo sem perdas.
    pub fn is_editable(&self) -> bool {
        !self.lossy
    }
}

/// Interpreta os bytes como UTF-8.
pub fn decode(bytes: &[u8]) -> Decoded {
    let (bom, body) = match bytes.strip_prefix(BOM) {
        Some(body) => (true, body),
        None => (false, bytes),
    };
    match std::str::from_utf8(body) {
        Ok(text) => Decoded {
            text: text.to_owned(),
            bom,
            lossy: false,
        },
        Err(_) => Decoded {
            text: String::from_utf8_lossy(body).into_owned(),
            bom,
            lossy: true,
        },
    }
}

/// Bytes para gravar, com a BOM quando o arquivo original a tinha.
pub fn encode(text: &str, bom: bool) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len() + if bom { BOM.len() } else { 0 });
    if bom {
        bytes.extend_from_slice(BOM);
    }
    bytes.extend_from_slice(text.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_utf8_with_and_without_bom() {
        for bytes in [&b"ol\xC3\xA1"[..], b"\xEF\xBB\xBFol\xC3\xA1"] {
            let decoded = decode(bytes);
            assert_eq!(decoded.text, "olá");
            assert!(decoded.is_editable());
            assert_eq!(encode(&decoded.text, decoded.bom), bytes);
        }
    }

    #[test]
    fn marks_invalid_bytes_as_lossy() {
        let decoded = decode(b"caf\xE9");
        assert!(decoded.lossy);
        assert_eq!(decoded.text, "caf\u{FFFD}");
    }
}
