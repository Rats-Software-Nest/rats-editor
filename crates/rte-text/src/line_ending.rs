//! Fim de linha (J.09).
//!
//! Internamente o motor só usa `\n`. Ao carregar, `\r\n` e `\r` sozinho viram
//! `\n`; ao salvar, o fim de linha do buffer é reaplicado. Assim um `\r` nunca
//! fica colado a um `\n` dentro do buffer, o que criaria uma quebra `\r\n`
//! nova ao salvar.

use std::borrow::Cow;

/// Sequência de fim de linha de um arquivo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineEnding {
    /// `\n`, padrão no Linux e no macOS.
    #[default]
    Lf,
    /// `\r\n`, padrão no Windows.
    CrLf,
    /// `\r` sozinho, dos arquivos do Mac clássico.
    Cr,
}

impl LineEnding {
    /// Texto da sequência.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

/// Fins de linha encontrados em um texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detected {
    /// O mais frequente; em empate, o primeiro na ordem `fallback`, `\n`,
    /// `\r\n`, `\r`; sem linhas, `fallback`.
    pub line_ending: LineEnding,
    /// O texto mistura mais de um tipo.
    pub mixed: bool,
}

/// Conta os fins de linha do texto.
pub fn detect(text: &str, fallback: LineEnding) -> Detected {
    let bytes = text.as_bytes();
    let (mut lf, mut crlf, mut cr) = (0usize, 0usize, 0usize);
    for (index, &byte) in bytes.iter().enumerate() {
        match byte {
            b'\n' if index > 0 && bytes[index - 1] == b'\r' => crlf += 1,
            b'\n' => lf += 1,
            b'\r' if bytes.get(index + 1) != Some(&b'\n') => cr += 1,
            _ => {}
        }
    }
    let count = |ending: LineEnding| match ending {
        LineEnding::Lf => lf,
        LineEnding::CrLf => crlf,
        LineEnding::Cr => cr,
    };
    let line_ending = [fallback, LineEnding::Lf, LineEnding::CrLf, LineEnding::Cr]
        .into_iter()
        .fold(fallback, |best, ending| {
            if count(ending) > count(best) {
                ending
            } else {
                best
            }
        });
    Detected {
        line_ending,
        mixed: [lf, crlf, cr].iter().filter(|&&n| n > 0).count() > 1,
    }
}

/// Troca `\r\n` e `\r` sozinho por `\n`.
pub fn normalize(text: &str) -> Cow<'_, str> {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n").into()
    } else {
        text.into()
    }
}

/// Aplica o fim de linha a um texto que só usa `\n`.
pub fn apply(text: &str, line_ending: LineEnding) -> String {
    match line_ending {
        LineEnding::Lf => text.to_owned(),
        other => text.replace('\n', other.as_str()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_majority_and_mixture() {
        let only_crlf = detect("a\r\nb\r\n", LineEnding::Lf);
        assert_eq!(only_crlf.line_ending, LineEnding::CrLf);
        assert!(!only_crlf.mixed);
        let mixed = detect("a\nb\nc\r\n", LineEnding::CrLf);
        assert_eq!(mixed.line_ending, LineEnding::Lf);
        assert!(mixed.mixed);
        assert_eq!(
            detect("sem linhas", LineEnding::CrLf).line_ending,
            LineEnding::CrLf
        );
        assert_eq!(
            detect("a\rb\rc", LineEnding::Lf).line_ending,
            LineEnding::Cr
        );
        assert!(detect("a\rb\nc", LineEnding::Lf).mixed);
        assert_eq!(
            detect("a\nb\r\n", LineEnding::CrLf).line_ending,
            LineEnding::CrLf
        );
    }

    #[test]
    fn normalizes_and_restores() {
        assert_eq!(normalize("a\r\nb\rc\n"), "a\nb\nc\n");
        assert_eq!(normalize("a\r\r\nb"), "a\n\nb");
        assert_eq!(apply("a\nb", LineEnding::CrLf), "a\r\nb");
        assert_eq!(apply("a\nb", LineEnding::Cr), "a\rb");
    }
}
