//! Padrão de busca: texto literal ou expressão regular (L.2).
//!
//! [`Pattern`] junta as duas buscas atrás da mesma interface, usada pela
//! busca e pela substituição do editor. A expressão regular usa o crate
//! `regex`, que roda em tempo linear (sem retrocesso explosivo) e não aceita
//! referências para trás nem lookaround. `^` e `$` valem por linha.
//!
//! Como na busca literal, resultados só começam e terminam em fronteiras de
//! grafema, "palavra inteira" exige que o resultado não esteja colado a
//! letras, dígitos ou `_`, e resultados vazios (`^`, `a*`) são pulados.
//!
//! Limite conhecido: quando o resultado mais à esquerda é recusado por essas
//! regras, a busca segue a partir do caractere seguinte, sem tentar outro
//! resultado que comece na mesma posição (`ab|abc` com palavra inteira não
//! acha `abc`).

use crate::{
    line_ending,
    search::{self, SearchOptions},
    unicode::is_grapheme_boundary_str,
};
use std::{borrow::Cow, fmt, ops::Range};

/// Limite do tamanho da expressão compilada, para uma consulta digitada não
/// consumir memória demais.
const REGEX_SIZE_LIMIT: usize = 8 * 1024 * 1024;

/// Erro de sintaxe da expressão regular, numa linha.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternError(String);

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PatternError {}

/// Consulta pronta para buscar e substituir.
#[derive(Debug, Clone)]
pub struct Pattern {
    kind: Kind,
    options: SearchOptions,
}

#[derive(Debug, Clone)]
enum Kind {
    Literal(String),
    Regex(regex::Regex),
}

impl Pattern {
    /// Consulta literal; quebras `\r\n` viram `\n`, como no buffer.
    pub fn literal(query: &str, options: SearchOptions) -> Self {
        Self {
            kind: Kind::Literal(line_ending::normalize(query).into_owned()),
            options,
        }
    }

    /// Expressão regular. Sem diferenciar maiúsculas, a comparação ignora a
    /// caixa em Unicode.
    pub fn regex(query: &str, options: SearchOptions) -> Result<Self, PatternError> {
        let regex = regex::RegexBuilder::new(query)
            .case_insensitive(!options.case_sensitive)
            .multi_line(true)
            .size_limit(REGEX_SIZE_LIMIT)
            .build()
            .map_err(|error| PatternError(summary(&error)))?;
        Ok(Self {
            kind: Kind::Regex(regex),
            options,
        })
    }

    /// Literal ou expressão regular, conforme `regex`.
    pub fn new(query: &str, options: SearchOptions, regex: bool) -> Result<Self, PatternError> {
        if regex {
            Self::regex(query, options)
        } else {
            Ok(Self::literal(query, options))
        }
    }

    /// Texto literal escrito como expressão regular.
    pub fn escape(text: &str) -> String {
        regex::escape(text)
    }

    pub fn is_empty(&self) -> bool {
        match &self.kind {
            Kind::Literal(query) => query.is_empty(),
            Kind::Regex(regex) => regex.as_str().is_empty(),
        }
    }

    pub fn is_regex(&self) -> bool {
        matches!(self.kind, Kind::Regex(_))
    }

    /// Primeiro resultado que começa dentro de `starts` (pode terminar depois
    /// do fim do intervalo).
    pub fn find_between(&self, text: &str, starts: Range<usize>) -> Option<Range<usize>> {
        match &self.kind {
            Kind::Literal(query) => search::find_between(text, query, starts, self.options),
            Kind::Regex(regex) => {
                let mut from = starts.start;
                while from <= text.len() && from < starts.end {
                    let found = regex.find_at(text, from)?;
                    let range = found.range();
                    if range.start >= starts.end {
                        return None;
                    }
                    if self.accepts(text, &range) {
                        return Some(range);
                    }
                    // Avança um caractere a partir do início do resultado
                    // recusado (vazio, no meio de um grafema ou colado a uma
                    // palavra).
                    from =
                        range.start + text[range.start..].chars().next().map_or(1, char::len_utf8);
                }
                None
            }
        }
    }

    /// Primeiro resultado que começa em `from` ou depois.
    pub fn find_from(&self, text: &str, from: usize) -> Option<Range<usize>> {
        self.find_between(text, from..text.len() + 1)
    }

    /// Todos os resultados, sem sobreposição, do início para o fim.
    pub fn find_all(&self, text: &str) -> Vec<Range<usize>> {
        let mut results = Vec::new();
        let mut from = 0;
        while let Some(found) = self.find_from(text, from) {
            from = found.end;
            results.push(found);
        }
        results
    }

    /// Próximo resultado a partir de `from`, voltando ao início se preciso.
    pub fn find_next(&self, text: &str, from: usize) -> Option<Range<usize>> {
        self.find_from(text, from)
            .or_else(|| self.find_from(text, 0))
    }

    /// Último resultado que termina em `before` ou antes, voltando ao fim se
    /// preciso.
    pub fn find_previous(&self, text: &str, before: usize) -> Option<Range<usize>> {
        let all = self.find_all(text);
        all.iter()
            .rev()
            .find(|found| found.end <= before)
            .or_else(|| all.last())
            .cloned()
    }

    /// `text` com todos os resultados trocados por `replacement` (expandido
    /// como em [`Pattern::expand`]) e quantos foram trocados.
    pub fn replace_all(&self, text: &str, replacement: &str) -> (String, usize) {
        let found = self.find_all(text);
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for range in &found {
            out.push_str(&text[last..range.start]);
            out.push_str(&self.expand(text, range.clone(), replacement));
            last = range.end;
        }
        out.push_str(&text[last..]);
        (out, found.len())
    }

    /// Texto que substitui o resultado `found`. Na expressão regular,
    /// `$1`, `${nome}` e `$$` vêm dos grupos; no literal, `replacement` entra
    /// como está.
    pub fn expand<'a>(
        &self,
        text: &str,
        found: Range<usize>,
        replacement: &'a str,
    ) -> Cow<'a, str> {
        let replacement = line_ending::normalize(replacement);
        match &self.kind {
            Kind::Literal(_) => replacement,
            Kind::Regex(regex) => {
                let Some(captures) = regex.captures_at(text, found.start) else {
                    return replacement;
                };
                // O resultado guardado pode ter sido aceito depois de pular
                // outro que começava antes; só expande se for o mesmo.
                if captures.get(0).map(|m| m.range()) != Some(found) {
                    return replacement;
                }
                let mut expanded = String::new();
                captures.expand(&replacement, &mut expanded);
                Cow::Owned(expanded)
            }
        }
    }

    fn accepts(&self, text: &str, range: &Range<usize>) -> bool {
        !range.is_empty()
            && is_grapheme_boundary_str(text, range.start)
            && is_grapheme_boundary_str(text, range.end)
            && (!self.options.whole_word || search::is_whole_word(text, range.clone()))
    }
}

/// Última linha útil da mensagem do `regex` (a primeira repete a expressão e
/// aponta a coluna).
fn summary(error: &regex::Error) -> String {
    match error {
        regex::Error::CompiledTooBig(_) => "expressão regular grande demais".into(),
        regex::Error::Syntax(message) => message
            .lines()
            .rev()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .map(|line| line.trim_start_matches("error: ").to_owned())
            .unwrap_or_else(|| "expressão regular inválida".into()),
        _ => "expressão regular inválida".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXACT: SearchOptions = SearchOptions {
        case_sensitive: true,
        whole_word: false,
    };

    #[test]
    fn regex_finds_with_groups_and_lines() {
        let pattern = Pattern::regex(r"(\w+)@(\w+)", EXACT).unwrap();
        let text = "a@b c@d";
        assert_eq!(pattern.find_all(text), vec![0..3, 4..7]);
        assert_eq!(pattern.expand(text, 4..7, "$2@$1"), "d@c");
        assert_eq!(pattern.expand(text, 0..3, "$$"), "$");
        let lines = Pattern::regex("^x", EXACT).unwrap();
        assert_eq!(lines.find_all("x\nx"), vec![0..1, 2..3]);
    }

    #[test]
    fn regex_skips_empty_and_split_graphemes_and_words() {
        let empty = Pattern::regex("a*", EXACT).unwrap();
        assert_eq!(empty.find_all("baab"), vec![1..3]);
        let accent = Pattern::regex("e", EXACT).unwrap();
        assert!(accent.find_all("e\u{301}").is_empty());
        let words = SearchOptions {
            case_sensitive: true,
            whole_word: true,
        };
        let cat = Pattern::regex("cat", words).unwrap();
        assert_eq!(cat.find_all("concat cat"), vec![7..10]);
    }

    #[test]
    fn regex_ignores_case_and_reports_errors() {
        let pattern = Pattern::regex("ação", SearchOptions::default()).unwrap();
        assert_eq!(pattern.find_all("AÇÃO ação").len(), 2);
        let error = Pattern::regex("(a", EXACT).unwrap_err().to_string();
        assert!(!error.contains('\n'), "{error}");
        assert!(error.contains("unclosed"), "{error}");
    }

    #[test]
    fn literal_keeps_replacement_verbatim() {
        let pattern = Pattern::literal("a", EXACT);
        assert_eq!(pattern.expand("a", 0..1, "$1"), "$1");
        assert_eq!(pattern.find_between("a a a", 1..3), Some(2..3));
        assert_eq!(pattern.find_previous("a a", 2), Some(0..1));
    }

    #[test]
    fn replace_all_expands_groups() {
        let pattern = Pattern::regex(r"(\w)=(\d)", EXACT).unwrap();
        assert_eq!(
            pattern.replace_all("a=1 b=2", "$2=$1"),
            ("1=a 2=b".to_owned(), 2)
        );
        let literal = Pattern::literal("x", EXACT);
        assert_eq!(literal.replace_all("axbx", "$1"), ("a$1b$1".to_owned(), 2));
    }
}
