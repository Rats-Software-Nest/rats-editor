//! Fontes de reserva da janela (Frente M, parte 2).
//!
//! Para os caracteres que a fonte principal não tem (emoji em contorno,
//! ideogramas, símbolos), a janela consulta outras fontes na ordem que o
//! fontconfig indicar para `monospace`. Só entram fontes que a janela sabe
//! desenhar: a primeira de cada arquivo, em TrueType ou CFF e sem cores em
//! bitmap. Os bytes de cada candidata são conferidos como a janela faz
//! (altura positiva, tabelas `hhea` e `hmtx`), porque uma reserva inválida
//! impediria a janela de abrir. As fontes ficam na memória, então há limite de quantidade e de
//! bytes (as coleções de ideogramas passam de 15 MiB). Sem o fontconfig, não
//! há reservas e a janela abre do mesmo jeito.

use std::{ffi::OsStr, fs, os::unix::ffi::OsStrExt, path::PathBuf, process::Command};
use ttf_parser::{Face, RawFace, Tag};

/// Quantas fontes de reserva, no máximo.
pub const MAX_FONTS: usize = 12;
/// Bytes somados das fontes de reserva, no máximo.
pub const MAX_BYTES: u64 = 64 << 20;

/// Campos de [`Installed`], com o caminho no fim porque ele aceita qualquer byte.
const FORMAT: &str = "%{index}|%{fontformat}|%{color}|%{weight}|%{slant}|%{file}\n";

/// Peso a partir do qual o fontconfig considera uma fonte seminegrita.
const SEMIBOLD: u32 = 180;

/// Bytes das fontes de reserva, sem a principal (`main`).
pub fn load(main: &[u8]) -> Vec<Vec<u8>> {
    let Ok(output) = Command::new("fc-match")
        .args(["--sort", "--format", FORMAT, "monospace"])
        .stderr(std::process::Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    choose(
        output
            .stdout
            .split(|byte| *byte == b'\n')
            .filter_map(Installed::parse),
        |path| fs::metadata(path).map_or(u64::MAX, |file| file.len()),
        |path| fs::read(path).ok(),
        main,
    )
}

/// Escolhe, na ordem, as fontes utilizáveis em estilo normal que cabem nos
/// limites.
fn choose(
    fonts: impl Iterator<Item = Installed>,
    size: impl Fn(&PathBuf) -> u64,
    read: impl Fn(&PathBuf) -> Option<Vec<u8>>,
    main: &[u8],
) -> Vec<Vec<u8>> {
    let mut left = MAX_BYTES;
    let mut chosen: Vec<Vec<u8>> = Vec::new();
    for font in fonts {
        if chosen.len() >= MAX_FONTS {
            break;
        }
        if !font.usable() || font.bold() || font.italic {
            continue;
        }
        let bytes = size(&font.path);
        if bytes > left {
            continue;
        }
        let Some(content) = read(&font.path) else {
            continue;
        };
        if content == main || chosen.contains(&content) || !drawable(&content) {
            continue;
        }
        left -= bytes;
        chosen.push(content);
    }
    chosen
}

/// A janela aceita a fonte como reserva: as mesmas leituras que o `rats-wgpu`
/// faz ao ajustar a célula, e nada de glifos coloridos em bitmap (que o
/// fontconfig antigo não informa).
fn drawable(bytes: &[u8]) -> bool {
    let Ok(face) = Face::parse(bytes, 0) else {
        return false;
    };
    if face.height() <= 0 {
        return false;
    }
    let Ok(raw) = RawFace::parse(bytes, 0) else {
        return false;
    };
    if [b"CBDT", b"sbix"]
        .iter()
        .any(|tag| raw.table(Tag::from_bytes(tag)).is_some())
    {
        return false;
    }
    let count = raw
        .table(Tag::from_bytes(b"hhea"))
        .and_then(|hhea| hhea.get(34..36))
        .map_or(0, |count| {
            usize::from(u16::from_be_bytes([count[0], count[1]]))
        });
    let glyph = usize::from(face.glyph_index('m').unwrap_or_default().0);
    count > 0
        && raw
            .table(Tag::from_bytes(b"hmtx"))
            .is_some_and(|hmtx| hmtx.len() >= glyph.min(count - 1) * 4 + 2)
}

/// Uma fonte que o fontconfig encontrou.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Installed {
    index: u32,
    /// TrueType ou CFF, os formatos que a janela lê.
    outline: bool,
    color: bool,
    weight: u32,
    italic: bool,
    path: PathBuf,
}

impl Installed {
    fn parse(line: &[u8]) -> Option<Self> {
        let mut fields = line.splitn(6, |byte| *byte == b'|');
        let mut text = || std::str::from_utf8(fields.next()?).ok();
        Some(Self {
            index: text()?.parse().ok()?,
            outline: matches!(text()?, "TrueType" | "CFF"),
            // O fontconfig anterior ao 2.13.1 não informa a cor: na dúvida,
            // a fonte fica de fora (os bytes também são conferidos).
            color: text()? != "False",
            // Uma fonte variável traz um intervalo no lugar do número.
            weight: text()?.parse().unwrap_or(0),
            italic: text()?.parse().unwrap_or(0) > 0,
            path: fields
                .next()
                .filter(|path| !path.is_empty())
                .map(|path| OsStr::from_bytes(path).into())?,
        })
    }

    /// A janela só lê a primeira fonte de um arquivo e não desenha as que têm
    /// cores em bitmap, que apareceriam vazias.
    fn usable(&self) -> bool {
        self.index == 0 && self.outline && !self.color
    }

    fn bold(&self) -> bool {
        self.weight >= SEMIBOLD
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Fonte mínima válida para os testes de escolha.
    const SYSTEM_FONT: &str = "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf";

    #[test]
    fn reads_what_fontconfig_reports() {
        let font = Installed::parse(b"0|CFF|False|200|100|/f/a|b.otf").unwrap();
        assert!(font.usable() && font.bold() && font.italic);
        assert_eq!(font.path, PathBuf::from("/f/a|b.otf"));
        let usable = |line: &[u8]| Installed::parse(line).unwrap().usable();
        assert!(usable(b"0|TrueType|False|[40 210]|0|/f/a.ttf"));
        assert!(!usable(b"2|TrueType|False|80|0|/f/a.ttc"));
        assert!(!usable(b"0|TrueType|True|80|0|/f/cores.ttf"));
        assert!(!usable(b"0|Type 1|False|80|0|/f/a.pfb"));
        assert!(!usable(b"0|TrueType||80|0|/f/sem-cor-informada.ttf"));
        for line in [&b""[..], b"0|CFF|False|80|0|", b"x|CFF|False|80|0|/f"] {
            assert_eq!(Installed::parse(line), None);
        }
    }

    #[test]
    fn rejects_bytes_the_window_cannot_use() {
        assert!(!drawable(b""));
        assert!(!drawable(b"wOF2 nao e uma fonte"));
        if let Ok(font) = fs::read(SYSTEM_FONT) {
            assert!(drawable(&font));
        }
    }

    #[test]
    fn keeps_order_limits_and_skips_the_main_font() {
        let Ok(font) = fs::read(SYSTEM_FONT) else {
            return;
        };
        // Bytes distintos que a janela aceita: a mesma fonte com sufixos.
        let variant = |tag: &[u8]| [font.as_slice(), tag].concat();
        let files: HashMap<PathBuf, Vec<u8>> = [
            ("/f/principal.ttf", variant(b"principal")),
            ("/f/emoji.ttf", variant(b"emoji")),
            ("/f/negrito.ttf", variant(b"negrito")),
            ("/f/grande.ttf", vec![0; (MAX_BYTES + 1) as usize]),
            ("/f/quebrada.ttf", b"quebrada".to_vec()),
            ("/f/cjk.otf", variant(b"cjk")),
        ]
        .into_iter()
        .map(|(path, bytes)| (PathBuf::from(path), bytes))
        .collect();
        let lines = [
            &b"0|TrueType|False|80|0|/f/principal.ttf"[..],
            b"0|TrueType|False|80|0|/f/emoji.ttf",
            b"0|TrueType|False|200|0|/f/negrito.ttf",
            b"0|TrueType|False|80|0|/f/grande.ttf",
            b"0|TrueType|False|80|0|/f/quebrada.ttf",
            b"0|CFF|False|80|0|/f/cjk.otf",
            b"0|CFF|False|80|0|/f/cjk.otf",
        ];
        let chosen = choose(
            lines.iter().filter_map(|line| Installed::parse(line)),
            |path| files[path].len() as u64,
            |path| files.get(path).cloned(),
            &variant(b"principal"),
        );
        assert_eq!(chosen, vec![variant(b"emoji"), variant(b"cjk")]);
    }
}
