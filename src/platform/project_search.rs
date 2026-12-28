//! Busca no conteúdo dos arquivos do workspace (Frente L, L.3).
//!
//! A varredura roda numa thread própria e manda os resultados por arquivo,
//! aos poucos, por um canal. Ela respeita `.gitignore`, `.ignore` e o
//! exclude do Git (crate `ignore`, mesmo sem repositório), pula pastas
//! ocultas e as de [`SEARCH_SKIPPED`], não
//! segue links simbólicos (nada fora do projeto é lido por um link de dentro)
//! e ignora arquivos binários (com byte nulo no começo), grandes demais ou que
//! não são UTF-8. Há limite de arquivos lidos e de resultados, e a busca pode
//! ser cancelada a qualquer momento.
//!
//! A busca lê o disco: alterações não salvas de documentos abertos não
//! entram.

use super::{fs_store::stamp_of, workspace::SEARCH_SKIPPED};
use rte_core::app::store::FileStamp;
use rte_text::Pattern;
use std::{
    fs,
    io::Read,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

/// Limites de uma busca.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SearchLimits {
    /// Arquivos lidos no máximo.
    pub max_files: usize,
    /// Arquivos maiores que isto são pulados.
    pub max_file_bytes: u64,
    /// Para depois deste número de linhas com resultado.
    pub max_results: usize,
    /// Texto da linha guardado para mostrar, em caracteres.
    pub max_line_chars: usize,
}

impl Default for SearchLimits {
    fn default() -> Self {
        Self {
            max_files: 50_000,
            max_file_bytes: 8 * 1024 * 1024,
            max_results: 5_000,
            max_line_chars: 400,
        }
    }
}

/// Linha com um ou mais resultados.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineMatch {
    /// Linha, contada a partir de 0.
    pub line: usize,
    /// Texto da linha, sem a quebra, cortado em `max_line_chars`.
    pub text: String,
    /// Resultados em bytes da linha (só os que começam no texto guardado).
    pub ranges: Vec<Range<usize>>,
}

/// Resultados de um arquivo, com o caminho relativo à raiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMatches {
    pub path: PathBuf,
    pub lines: Vec<LineMatch>,
    /// Marca do arquivo quando foi lido, para a substituição (L.4) recusar
    /// um arquivo que mudou depois da busca.
    pub stamp: FileStamp,
}

/// Por que a busca parou antes de ler tudo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Truncated {
    Files,
    Results,
}

/// Resumo ao fim da busca.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Summary {
    /// Arquivos lidos.
    pub files: usize,
    /// Arquivos pulados: binários, grandes, que não são UTF-8 ou ilegíveis.
    pub skipped: usize,
    pub truncated: Option<Truncated>,
    pub cancelled: bool,
}

/// O que a thread de busca manda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SearchEvent {
    File(FileMatches),
    Done(Summary),
}

/// Busca em andamento. Soltar o valor cancela a busca.
#[derive(Debug)]
pub struct SearchHandle {
    cancel: Arc<AtomicBool>,
    events: Receiver<SearchEvent>,
}

impl SearchHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Eventos que já chegaram, sem esperar. A lista termina com
    /// [`SearchEvent::Done`] quando a busca acaba.
    pub fn drain(&self) -> Vec<SearchEvent> {
        let mut events = Vec::new();
        loop {
            match self.events.try_recv() {
                Ok(event) => events.push(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    // A thread terminou sem mandar o resumo (pânico).
                    if !matches!(events.last(), Some(SearchEvent::Done(_))) {
                        events.push(SearchEvent::Done(Summary {
                            cancelled: true,
                            ..Summary::default()
                        }));
                    }
                    break;
                }
            }
        }
        events
    }
}

impl Drop for SearchHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Começa a buscar `pattern` nos arquivos de `root`, numa thread.
pub fn start(root: PathBuf, pattern: Arc<Pattern>, limits: SearchLimits) -> SearchHandle {
    let cancel = Arc::new(AtomicBool::new(false));
    let (sender, events) = mpsc::channel();
    let flag = cancel.clone();
    let spawned = thread::Builder::new()
        .name("rte-busca".into())
        .spawn(move || {
            let summary = search(&root, &pattern, limits, &flag, |file| {
                // Sem receptor (busca descartada), não há para quem mandar.
                let _ = sender.send(SearchEvent::File(file));
            });
            let _ = sender.send(SearchEvent::Done(summary));
        });
    if spawned.is_err() {
        // Sem thread, o canal fecha e `drain` informa o fim.
        cancel.store(true, Ordering::Relaxed);
    }
    SearchHandle { cancel, events }
}

/// Busca de uma vez, chamando `found` para cada arquivo com resultado, na
/// ordem dos caminhos. Usada pela thread de [`start`] e pelos testes.
pub fn search(
    root: &Path,
    pattern: &Pattern,
    limits: SearchLimits,
    cancel: &AtomicBool,
    mut found: impl FnMut(FileMatches),
) -> Summary {
    let mut summary = Summary::default();
    let mut results = 0;
    let walker = ignore::WalkBuilder::new(root)
        .hidden(true)
        // Ignores de pastas acima da raiz não valem: o projeto pode não fazer
        // parte do repositório delas.
        .parents(false)
        .git_ignore(true)
        .git_exclude(true)
        .git_global(false)
        .require_git(false)
        .follow_links(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|entry| {
            !(entry.depth() > 0
                && entry.file_type().is_some_and(|kind| kind.is_dir())
                && entry
                    .file_name()
                    .to_str()
                    .is_some_and(|name| SEARCH_SKIPPED.contains(&name) || name == ".git"))
        })
        .build();
    for entry in walker {
        if cancel.load(Ordering::Relaxed) {
            summary.cancelled = true;
            break;
        }
        let Ok(entry) = entry else {
            summary.skipped += 1;
            continue;
        };
        // Links simbólicos não são seguidos nem lidos.
        if entry.path_is_symlink() || !entry.file_type().is_some_and(|kind| kind.is_file()) {
            continue;
        }
        if summary.files >= limits.max_files {
            summary.truncated = Some(Truncated::Files);
            break;
        }
        summary.files += 1;
        let Some((text, stamp)) = read_text(entry.path(), limits.max_file_bytes) else {
            summary.skipped += 1;
            continue;
        };
        let lines = matches_in(&text, pattern, limits.max_line_chars, cancel);
        if lines.is_empty() {
            continue;
        }
        let room = limits.max_results - results;
        let mut lines = lines;
        if lines.len() >= room {
            lines.truncate(room);
            summary.truncated = Some(Truncated::Results);
        }
        results += lines.len();
        let path = entry
            .path()
            .strip_prefix(root)
            .unwrap_or(entry.path())
            .to_path_buf();
        found(FileMatches { path, lines, stamp });
        if summary.truncated.is_some() {
            break;
        }
    }
    summary
}

/// Texto do arquivo, ou `None` se for grande demais, binário, não UTF-8 ou
/// ilegível. A marca de ordem de bytes do UTF-8 é removida, como no editor.
fn read_text(path: &Path, max_bytes: u64) -> Option<(String, FileStamp)> {
    let mut file = fs::File::open(path).ok()?;
    let metadata = file.metadata().ok()?;
    if metadata.len() > max_bytes {
        return None;
    }
    let stamp = stamp_of(&metadata);
    let mut bytes = Vec::new();
    file.by_ref()
        .take(max_bytes + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > max_bytes || bytes[..bytes.len().min(8192)].contains(&0) {
        return None;
    }
    let mut text = String::from_utf8(bytes).ok()?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Some((text, stamp))
}

/// Resultados de `pattern` em `text`, agrupados por linha.
fn matches_in(
    text: &str,
    pattern: &Pattern,
    max_line_chars: usize,
    cancel: &AtomicBool,
) -> Vec<LineMatch> {
    let mut lines: Vec<LineMatch> = Vec::new();
    // Linha corrente e onde ela começa, avançando junto com os resultados.
    let mut line = 0;
    let mut line_start = 0;
    let mut from = 0;
    while let Some(found) = pattern.find_from(text, from) {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        from = found.end;
        while let Some(newline) = text[line_start..found.start].find('\n') {
            line_start += newline + 1;
            line += 1;
        }
        let line_end = text[line_start..]
            .find('\n')
            .map_or(text.len(), |offset| line_start + offset);
        let full = text[line_start..line_end].trim_end_matches('\r');
        let shown_end = full
            .char_indices()
            .nth(max_line_chars)
            .map_or(full.len(), |(index, _)| index);
        let start = found.start - line_start;
        let end = (found.end - line_start).min(shown_end);
        let same_line = lines.last().is_some_and(|last| last.line == line);
        if !same_line {
            lines.push(LineMatch {
                line,
                text: full[..shown_end].to_owned(),
                ranges: Vec::new(),
            });
        }
        if start < shown_end
            && let Some(last) = lines.last_mut()
        {
            last.ranges.push(start..end.max(start));
        }
    }
    lines
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;
    use rte_text::SearchOptions;

    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("target")).unwrap();
        fs::create_dir_all(root.join(".oculta")).unwrap();
        fs::create_dir_all(root.join("gerado")).unwrap();
        fs::write(root.join(".gitignore"), "gerado/\n*.log\n").unwrap();
        fs::write(root.join("src/a.rs"), "fn gato() {}\n// gato gato\n").unwrap();
        fs::write(root.join("src/b.rs"), "\u{feff}gato\r\noutro\r\n").unwrap();
        fs::write(root.join("target/x.rs"), "gato\n").unwrap();
        fs::write(root.join(".oculta/x.rs"), "gato\n").unwrap();
        fs::write(root.join("gerado/x.rs"), "gato\n").unwrap();
        fs::write(root.join("registro.log"), "gato\n").unwrap();
        fs::write(root.join("bin.dat"), b"gato\0").unwrap();
        fs::write(root.join("latin1.txt"), b"gato \xe9\n").unwrap();
        dir
    }

    fn run(root: &Path, query: &str, limits: SearchLimits) -> (Vec<FileMatches>, Summary) {
        let pattern = Pattern::literal(query, SearchOptions::default());
        let mut files = Vec::new();
        let summary = search(root, &pattern, limits, &AtomicBool::new(false), |file| {
            files.push(file)
        });
        (files, summary)
    }

    #[test]
    fn finds_by_line_and_respects_ignores() {
        let dir = project();
        let (files, summary) = run(dir.path(), "gato", SearchLimits::default());
        let paths: Vec<_> = files.iter().map(|file| file.path.clone()).collect();
        assert_eq!(
            paths,
            [PathBuf::from("src/a.rs"), PathBuf::from("src/b.rs")]
        );
        let a = &files[0].lines;
        assert_eq!(a.len(), 2);
        assert_eq!((a[0].line, a[0].ranges.clone()), (0, vec![3..7]));
        assert_eq!((a[1].line, a[1].ranges.clone()), (1, vec![3..7, 8..12]));
        // BOM removida e \r fora do texto da linha.
        assert_eq!(files[1].lines[0].text, "gato");
        assert_eq!(files[1].lines[0].ranges, vec![0..4]);
        assert_eq!(summary.skipped, 2, "binário e não UTF-8");
        assert!(summary.truncated.is_none() && !summary.cancelled);
    }

    #[test]
    fn stops_at_the_limits_and_cancels() {
        let dir = project();
        let limits = SearchLimits {
            max_results: 2,
            ..SearchLimits::default()
        };
        let (files, summary) = run(dir.path(), "gato", limits);
        assert_eq!(files.iter().map(|f| f.lines.len()).sum::<usize>(), 2);
        assert_eq!(summary.truncated, Some(Truncated::Results));
        let limits = SearchLimits {
            max_files: 1,
            ..SearchLimits::default()
        };
        let (_, summary) = run(dir.path(), "gato", limits);
        assert_eq!(summary.truncated, Some(Truncated::Files));
        let pattern = Pattern::literal("gato", SearchOptions::default());
        let summary = search(
            dir.path(),
            &pattern,
            SearchLimits::default(),
            &AtomicBool::new(true),
            |_| panic!("cancelada antes de começar"),
        );
        assert!(summary.cancelled);
    }

    #[test]
    fn long_lines_are_cut_and_threads_deliver_everything() {
        let dir = tempfile::tempdir().unwrap();
        let long = format!("{}gato fim gato\n", "x".repeat(20));
        fs::write(dir.path().join("a.txt"), &long).unwrap();
        let limits = SearchLimits {
            max_line_chars: 26,
            ..SearchLimits::default()
        };
        let (files, _) = run(dir.path(), "gato", limits);
        let line = &files[0].lines[0];
        assert_eq!(line.text.chars().count(), 26);
        assert_eq!(
            line.ranges,
            vec![20..24],
            "o segundo começa depois do corte"
        );
        let handle = start(
            dir.path().to_path_buf(),
            Arc::new(Pattern::literal("fim", SearchOptions::default())),
            SearchLimits::default(),
        );
        let mut events = Vec::new();
        while !matches!(events.last(), Some(SearchEvent::Done(_))) {
            events.extend(handle.drain());
            thread::yield_now();
        }
        assert_eq!(events.len(), 2);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_are_not_followed() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("segredo.txt"), "gato\n").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("fora")).unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("segredo.txt"),
            dir.path().join("link.txt"),
        )
        .unwrap();
        let (files, _) = run(dir.path(), "gato", SearchLimits::default());
        assert!(files.is_empty(), "{files:?}");
    }

    #[test]
    fn empty_matches_do_not_loop() {
        let pattern = Pattern::regex("a*", SearchOptions::default()).unwrap();
        let lines = matches_in("baab\nxyz\n", &pattern, 400, &AtomicBool::new(false));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].ranges, vec![1..3]);
    }
}
