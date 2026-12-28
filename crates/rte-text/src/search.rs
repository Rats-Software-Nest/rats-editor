//! Busca literal (J.08).
//!
//! Resultados só começam e terminam em fronteiras de grafema: buscar `e` não
//! acha o `e` de um `é` decomposto. Expressões regulares ficam para uma etapa
//! seguinte.

use crate::unicode::is_grapheme_boundary_str;
use std::ops::Range;

/// Opções de busca.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchOptions {
    /// Diferencia maiúsculas de minúsculas.
    pub case_sensitive: bool,
    /// Só aceita resultados que não estejam colados a letras, dígitos ou `_`.
    pub whole_word: bool,
}

/// Todos os resultados, sem sobreposição, do início para o fim.
pub fn find_all(text: &str, query: &str, options: SearchOptions) -> Vec<Range<usize>> {
    let mut results = Vec::new();
    let mut from = 0;
    while let Some(found) = find_from(text, query, from, options) {
        from = found.end;
        results.push(found);
    }
    results
}

/// Primeiro resultado que começa em `from` ou depois.
pub fn find_from(
    text: &str,
    query: &str,
    from: usize,
    options: SearchOptions,
) -> Option<Range<usize>> {
    find_between(text, query, from..text.len() + 1, options)
}

/// Primeiro resultado que começa dentro de `starts` (o resultado pode
/// terminar depois do fim do intervalo). Serve para buscar em pedaços, com
/// prazo entre um e outro.
pub fn find_between(
    text: &str,
    query: &str,
    starts: Range<usize>,
    options: SearchOptions,
) -> Option<Range<usize>> {
    let from = starts.start;
    if query.is_empty() || from > text.len() {
        return None;
    }
    let first = query.chars().next()?;
    let mut start = from;
    while let Some(candidate) = next_candidate(text, start, first, options.case_sensitive)
        .filter(|candidate| *candidate < starts.end)
    {
        if let Some(end) = match_at(text, candidate, query, options.case_sensitive)
            && is_grapheme_boundary_str(text, candidate)
            && is_grapheme_boundary_str(text, end)
            && (!options.whole_word || is_whole_word(text, candidate..end))
        {
            return Some(candidate..end);
        }
        start = candidate + text[candidate..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// Próxima posição a partir de `from` onde um resultado pode começar.
///
/// Pula direto para os candidatos: com diferença de maiúsculas, para o próximo
/// primeiro caractere da busca; sem ela e com primeiro caractere ASCII, para os
/// bytes iguais a ele sem considerar caixa ou que iniciam caracteres não ASCII
/// (como o sinal de Kelvin, cuja minúscula é `k`). Nos demais casos, testa cada
/// posição.
fn next_candidate(text: &str, from: usize, first: char, case_sensitive: bool) -> Option<usize> {
    let from = (from..=text.len()).find(|&i| text.is_char_boundary(i))?;
    let rest = &text[from..];
    let offset = if case_sensitive {
        rest.find(first)
    } else if first.is_ascii() {
        let wanted = first.to_ascii_lowercase() as u8;
        rest.bytes()
            .position(|b| b.to_ascii_lowercase() == wanted || b >= 0xC0)
    } else if rest.is_empty() {
        None
    } else {
        // Primeiro caractere não ASCII: qualquer posição pode corresponder.
        Some(0)
    }?;
    Some(from + offset)
}

/// Próximo resultado depois de `from`, voltando ao início se preciso.
pub fn find_next(
    text: &str,
    query: &str,
    from: usize,
    options: SearchOptions,
) -> Option<Range<usize>> {
    find_from(text, query, from, options).or_else(|| find_from(text, query, 0, options))
}

/// Último resultado que termina em `before` ou antes, voltando ao fim se preciso.
pub fn find_previous(
    text: &str,
    query: &str,
    before: usize,
    options: SearchOptions,
) -> Option<Range<usize>> {
    let all = find_all(text, query, options);
    all.iter()
        .rev()
        .find(|found| found.end <= before)
        .or_else(|| all.last())
        .cloned()
}

/// Fim do trecho de `text` a partir de `start` que corresponde a `query`.
fn match_at(text: &str, start: usize, query: &str, case_sensitive: bool) -> Option<usize> {
    if case_sensitive {
        return text[start..]
            .starts_with(query)
            .then(|| start + query.len());
    }
    let mut haystack = text[start..].char_indices();
    for wanted in query.chars() {
        let (_, found) = haystack.next()?;
        if !wanted.to_lowercase().eq(found.to_lowercase()) {
            return None;
        }
    }
    Some(
        haystack
            .next()
            .map_or(text.len(), |(offset, _)| start + offset),
    )
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

pub(crate) fn is_whole_word(text: &str, range: Range<usize>) -> bool {
    let before = text[..range.start].chars().next_back();
    let after = text[range.end..].chars().next();
    let first = text[range.clone()].chars().next();
    let last = text[range].chars().next_back();
    let open = !(first.is_some_and(is_word_char) && before.is_some_and(is_word_char));
    let close = !(last.is_some_and(is_word_char) && after.is_some_and(is_word_char));
    open && close
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXACT: SearchOptions = SearchOptions {
        case_sensitive: true,
        whole_word: false,
    };

    #[test]
    fn finds_literal_matches_without_overlap() {
        assert_eq!(find_all("aaaa", "aa", EXACT), vec![0..2, 2..4]);
        assert!(find_all("abc", "", EXACT).is_empty());
        assert_eq!(find_next("ab ab", "ab", 1, EXACT), Some(3..5));
        assert_eq!(find_next("ab ab", "ab", 4, EXACT), Some(0..2));
        assert_eq!(find_previous("ab ab", "ab", 4, EXACT), Some(0..2));
    }

    #[test]
    fn ignores_case_across_unicode() {
        let options = SearchOptions::default();
        assert_eq!(find_all("Ação AÇÃO ação", "ação", options).len(), 3);
        assert!(find_all("Ação", "ação", EXACT).is_empty());
        assert_eq!(find_all("ÇA ça", "çA", options).len(), 2);
        assert_eq!(find_all("k \u{212A}", "k", options), vec![0..1, 2..5]);
        assert_eq!(find_all("K k", "\u{212A}", options).len(), 2);
    }

    #[test]
    fn respects_graphemes_and_words() {
        assert!(find_all("e\u{301}", "e", EXACT).is_empty());
        let words = SearchOptions {
            case_sensitive: true,
            whole_word: true,
        };
        assert_eq!(
            find_all("cat concat cat_x cat.", "cat", words),
            vec![0..3, 17..20]
        );
        assert_eq!(find_all("a.b", ".", words), vec![1..2]);
    }

    #[test]
    fn finds_between_bounds_only() {
        let options = SearchOptions::default();
        assert_eq!(find_between("ab ab ab", "ab", 1..4, options), Some(3..5));
        assert_eq!(find_between("ab ab ab", "ab", 1..3, options), None);
        // O resultado pode passar do fim do intervalo.
        assert_eq!(find_between("xxabc", "abc", 0..3, options), Some(2..5));
    }
}
