//! Fim de linha (J.09).

/// Sequência de fim de linha de um arquivo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum LineEnding {
    /// `\n`, padrão no Linux e no macOS.
    #[default]
    Lf,
    /// `\r\n`, padrão no Windows.
    CrLf,
}

impl LineEnding {
    /// Texto da sequência.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
        }
    }
}

/// Fins de linha encontrados em um texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Detected {
    /// O mais frequente; em empate ou sem linhas, `fallback`.
    pub line_ending: LineEnding,
    /// O texto mistura `\n` e `\r\n`.
    pub mixed: bool,
}

/// Conta os fins de linha do texto. Um `\r` sozinho não é fim de linha.
pub fn detect(text: &str, fallback: LineEnding) -> Detected {
    let bytes = text.as_bytes();
    let (mut lf, mut crlf) = (0usize, 0usize);
    for (index, &byte) in bytes.iter().enumerate() {
        if byte == b'\n' {
            if index > 0 && bytes[index - 1] == b'\r' {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
    }
    let line_ending = match lf.cmp(&crlf) {
        std::cmp::Ordering::Greater => LineEnding::Lf,
        std::cmp::Ordering::Less => LineEnding::CrLf,
        std::cmp::Ordering::Equal => fallback,
    };
    Detected {
        line_ending,
        mixed: lf > 0 && crlf > 0,
    }
}

/// Troca cada `\r\n` por `\n`.
pub fn normalize(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains("\r\n") {
        text.replace("\r\n", "\n").into()
    } else {
        text.into()
    }
}

/// Aplica o fim de linha a um texto que só usa `\n`.
pub fn apply(text: &str, line_ending: LineEnding) -> String {
    match line_ending {
        LineEnding::Lf => text.to_owned(),
        LineEnding::CrLf => text.replace('\n', "\r\n"),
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
        assert_eq!(detect("a\rb", LineEnding::Lf).line_ending, LineEnding::Lf);
    }

    #[test]
    fn normalizes_and_restores() {
        assert_eq!(normalize("a\r\nb\rc\n"), "a\nb\rc\n");
        assert_eq!(apply("a\nb", LineEnding::CrLf), "a\r\nb");
    }
}
