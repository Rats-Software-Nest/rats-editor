//! Realce de sintaxe (K.05), independente do frontend.
//!
//! Usa as gramáticas padrão do `syntect` (as mesmas do `rats-widgets`) e
//! devolve papéis de sintaxe do `rats-theme` (`keyword`, `string`...) por
//! intervalo de bytes. O frontend troca cada papel pela cor do tema.
//!
//! O `syntect` analisa linha a linha a partir do início do arquivo. Para
//! realçar só as linhas visíveis sem reanalisar tudo a cada desenho, o estado
//! da análise é guardado a cada [`BLOCK`] linhas, e o da primeira linha da
//! tela também. Depois de uma edição, o buffer informa o primeiro byte
//! alterado ([`Buffer::first_change_since`]) e só os pontos depois dele são
//! descartados, sem reler o texto anterior.
//!
//! A análise é lenta (dezenas de microssegundos por linha), então cada chamada
//! recebe um prazo. Se a linha pedida está longe demais do último ponto
//! guardado, a chamada avança o que der, devolve `None` e o frontend desenha
//! sem realce até [`Highlighter::catch_up`] alcançar a linha.

use rte_text::{Buffer, TextStorage};
use std::{
    ops::Range,
    path::Path,
    sync::OnceLock,
    time::{Duration, Instant},
};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference, SyntaxSet};

/// Linhas entre dois pontos guardados da análise.
pub const BLOCK: usize = 128;
/// Arquivos maiores que isto não são realçados.
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
/// Uma linha maior que isto desliga o realce do documento: expressões
/// regulares em linhas enormes ficam lentas demais para o desenho.
pub const MAX_LINE_BYTES: usize = 16 * 1024;

static SYNTAXES: OnceLock<SyntaxSet> = OnceLock::new();

fn syntaxes() -> &'static SyntaxSet {
    SYNTAXES.get_or_init(SyntaxSet::load_defaults_newlines)
}

/// Papel de sintaxe, com o nome usado no `[syntax]` do `rats-theme`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    Comment,
    String,
    Number,
    Keyword,
    Operator,
    Function,
    Macro,
    Type,
    Module,
    Parameter,
}

impl Role {
    pub fn name(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::String => "string",
            Self::Number => "number",
            Self::Keyword => "keyword",
            Self::Operator => "operator",
            Self::Function => "function",
            Self::Macro => "macro",
            Self::Type => "type",
            Self::Module => "module",
            Self::Parameter => "parameter",
        }
    }
}

/// Escopos TextMate e o papel de cada um, do mais ao menos específico.
const SCOPES: &[(&str, Role)] = &[
    ("comment", Role::Comment),
    ("string", Role::String),
    ("constant.character", Role::String),
    ("markup.raw", Role::String),
    ("constant.numeric", Role::Number),
    ("constant.language", Role::Number),
    ("keyword.operator", Role::Operator),
    ("keyword", Role::Keyword),
    ("storage", Role::Keyword),
    ("markup.heading", Role::Keyword),
    ("support.macro", Role::Macro),
    ("entity.name.macro", Role::Macro),
    ("entity.name.function", Role::Function),
    ("support.function", Role::Function),
    ("variable.function", Role::Function),
    ("entity.name.type", Role::Type),
    ("entity.name.struct", Role::Type),
    ("entity.name.enum", Role::Type),
    ("entity.name.trait", Role::Type),
    ("entity.name.class", Role::Type),
    ("support.type", Role::Type),
    ("support.class", Role::Type),
    ("entity.name.namespace", Role::Module),
    ("entity.name.module", Role::Module),
    ("markup.underline.link", Role::Module),
    ("variable.parameter", Role::Parameter),
];

fn role_of(scopes: &ScopeStack) -> Option<Role> {
    scopes.as_slice().iter().rev().find_map(|scope| {
        let name = scope.build_string();
        SCOPES.iter().find_map(|(prefix, role)| {
            let rest = name.strip_prefix(prefix)?;
            (rest.is_empty() || rest.starts_with('.')).then_some(*role)
        })
    })
}

/// Trechos realçados de uma linha: bytes relativos ao início dela.
pub type LineSpans = Vec<(Range<usize>, Role)>;

#[derive(Clone)]
struct Checkpoint {
    state: ParseState,
    scopes: ScopeStack,
}

/// Realce de um documento, com os pontos guardados da análise.
pub struct Highlighter {
    syntax: Option<&'static SyntaxReference>,
    checkpoints: Vec<Checkpoint>,
    /// Estado no início da última faixa pedida, para rolar ou digitar na tela
    /// sem voltar ao ponto guardado do bloco.
    view: Option<(usize, Checkpoint)>,
    /// Trechos da última faixa pedida, válidos enquanto o texto não muda.
    cache: Option<(Range<usize>, Vec<LineSpans>)>,
    revision: Option<u64>,
    disabled: bool,
    /// Primeira linha pedida que o prazo não deixou alcançar.
    wanted: Option<usize>,
}

impl Highlighter {
    /// Escolhe a gramática pelo caminho (extensão ou nome) e, sem ele, pela
    /// primeira linha (como `#!/bin/sh`). Sem gramática, nada é realçado.
    pub fn new(path: Option<&Path>, first_line: &str) -> Self {
        let set = syntaxes();
        let by_path = path.and_then(|path| {
            let name = path.file_name()?.to_str()?;
            let extension = path.extension().and_then(|e| e.to_str());
            set.find_syntax_by_extension(name)
                .or_else(|| extension.and_then(|e| set.find_syntax_by_extension(e)))
        });
        let syntax = by_path
            .or_else(|| set.find_syntax_by_first_line(first_line))
            .filter(|syntax| syntax.name != "Plain Text");
        Self {
            syntax,
            checkpoints: Vec::new(),
            view: None,
            cache: None,
            revision: None,
            disabled: false,
            wanted: None,
        }
    }

    /// Esquece a análise guardada. O dono chama ao trocar o texto inteiro
    /// (recarregar), porque um buffer novo recomeça as revisões.
    pub fn reset(&mut self) {
        self.checkpoints.clear();
        self.view = None;
        self.cache = None;
        self.revision = None;
        self.disabled = false;
        self.wanted = None;
    }

    /// Há linhas pedidas que ainda não foram alcançadas.
    pub fn pending(&self) -> bool {
        self.wanted.is_some()
    }

    /// Continua a análise rumo à última linha pedida, dentro do prazo.
    /// Devolve `true` quando a alcançou (é hora de desenhar de novo).
    pub fn catch_up<S: TextStorage>(&mut self, buffer: &Buffer<S>, budget: Duration) -> bool {
        match self.wanted {
            Some(start) => self.spans(buffer, start..start, budget).is_some(),
            None => false,
        }
    }

    /// Nome da linguagem reconhecida, se houver.
    pub fn language(&self) -> Option<&'static str> {
        self.syntax
            .filter(|_| !self.disabled)
            .map(|syntax| syntax.name.as_str())
    }

    /// Trechos realçados das linhas `lines` do buffer. Linhas sem realce
    /// (ou documentos sem gramática) voltam vazias. `None` quando o prazo
    /// acabou antes de chegar a `lines.start`.
    pub fn spans<S: TextStorage>(
        &mut self,
        buffer: &Buffer<S>,
        lines: Range<usize>,
        budget: Duration,
    ) -> Option<Vec<LineSpans>> {
        let count = lines.len();
        let Some(syntax) = self.syntax else {
            return Some(vec![Vec::new(); count]);
        };
        if self.disabled || buffer.len_bytes() > MAX_BYTES {
            self.wanted = None;
            return Some(vec![Vec::new(); count]);
        }
        let deadline = Instant::now().checked_add(budget);
        self.validate(buffer);
        if let Some((range, spans)) = &self.cache
            && *range == lines
        {
            self.wanted = None;
            return Some(spans.clone());
        }
        if self.checkpoints.is_empty() {
            self.checkpoints.push(Checkpoint {
                state: ParseState::new(syntax),
                scopes: ScopeStack::new(),
            });
        }
        let total = buffer.len_lines();
        let end = lines.end.min(total);
        // Parte do ponto conhecido mais adiante que não passe do início pedido.
        let block = (lines.start / BLOCK).min(self.checkpoints.len() - 1);
        let mut base = block * BLOCK;
        let mut current = self.checkpoints[block].clone();
        if let Some((line, checkpoint)) = &self.view
            && *line <= lines.start
            && *line > base
        {
            base = *line;
            current = checkpoint.clone();
        }
        let mut result = Vec::with_capacity(count);
        for line in base..end {
            if line > 0 && line % BLOCK == 0 && line / BLOCK == self.checkpoints.len() {
                self.checkpoints.push(current.clone());
            }
            // O prazo é conferido entre blocos e só depois do primeiro, para cada
            // chamada guardar ao menos um ponto novo e a análise sempre andar.
            if line < lines.start
                && line > base
                && line % BLOCK == 0
                && deadline.is_some_and(|deadline| Instant::now() >= deadline)
            {
                self.wanted = Some(lines.start);
                return None;
            }
            if line == lines.start {
                self.view = Some((line, current.clone()));
            }
            let text = buffer.line(line);
            if text.len() > MAX_LINE_BYTES {
                self.disabled = true;
                self.wanted = None;
                return Some(vec![Vec::new(); count]);
            }
            let spans = parse_line(&mut current, &text);
            if line >= lines.start {
                result.push(spans);
            }
        }
        result.resize(count, Vec::new());
        self.wanted = None;
        self.cache = Some((lines, result.clone()));
        Some(result)
    }

    /// Descarta o que a última alteração invalidou: pontos guardados depois
    /// da primeira linha alterada, o estado da tela se ficou depois dela e os
    /// trechos guardados. Sem saber onde o texto mudou, recomeça do zero.
    fn validate<S: TextStorage>(&mut self, buffer: &Buffer<S>) {
        if self.revision == Some(buffer.revision()) {
            return;
        }
        let changed = match self
            .revision
            .and_then(|revision| buffer.first_change_since(revision))
        {
            Some(None) | Some(Some(usize::MAX)) => None,
            Some(Some(byte)) => Some(buffer.byte_to_line(byte.min(buffer.len_bytes()))),
            None => Some(0),
        };
        self.revision = Some(buffer.revision());
        let Some(line) = changed else {
            return;
        };
        // O ponto do bloco k vale enquanto as linhas antes de k * BLOCK não mudam.
        self.checkpoints.truncate(line / BLOCK + 1);
        if self.view.as_ref().is_some_and(|(view, _)| *view > line) {
            self.view = None;
        }
        self.cache = None;
    }
}

/// Analisa uma linha e devolve os trechos com papel. Um erro da gramática
/// deixa a linha sem realce.
fn parse_line(current: &mut Checkpoint, text: &str) -> LineSpans {
    let mut with_newline = String::with_capacity(text.len() + 1);
    with_newline.push_str(text);
    with_newline.push('\n');
    let Ok(operations) = current.state.parse_line(&with_newline, syntaxes()) else {
        return Vec::new();
    };
    let mut spans: LineSpans = Vec::new();
    let mut start = 0;
    let mut push = |range: Range<usize>, scopes: &ScopeStack| {
        if range.is_empty() {
            return;
        }
        if let Some(role) = role_of(scopes) {
            match spans.last_mut() {
                Some((last, last_role)) if *last_role == role && last.end == range.start => {
                    last.end = range.end;
                }
                _ => spans.push((range, role)),
            }
        }
    };
    for (offset, operation) in operations {
        let end = offset.min(text.len());
        push(start..end, &current.scopes);
        if current.scopes.apply(&operation).is_err() {
            return spans;
        }
        start = end;
    }
    push(start..text.len(), &current.scopes);
    spans
}

#[cfg(test)]
mod tests {
    use super::*;
    use rte_text::{LineEnding, RopeStorage};

    const FOREVER: Duration = Duration::from_secs(60);

    fn buffer(text: &str) -> Buffer<RopeStorage> {
        Buffer::from_text(text, LineEnding::Lf)
    }

    fn role_at(spans: &LineSpans, byte: usize) -> Option<Role> {
        spans
            .iter()
            .find(|(range, _)| range.contains(&byte))
            .map(|(_, role)| *role)
    }

    #[test]
    fn highlights_rust() {
        let text = "fn main() {\n    let x = 13; // nota\n    println!(\"oi\");\n}\n";
        let mut highlighter = Highlighter::new(Some(Path::new("src/main.rs")), "");
        assert_eq!(highlighter.language(), Some("Rust"));
        let spans = highlighter.spans(&buffer(text), 0..4, FOREVER).unwrap();
        assert_eq!(role_at(&spans[0], 0), Some(Role::Keyword));
        assert_eq!(role_at(&spans[0], 3), Some(Role::Function));
        assert_eq!(role_at(&spans[1], 12), Some(Role::Number));
        assert_eq!(role_at(&spans[1], 20), Some(Role::Comment));
        assert_eq!(role_at(&spans[2], 15), Some(Role::String));
    }

    #[test]
    fn keeps_state_across_blocks_and_edits() {
        // Um comentário de bloco aberto antes do primeiro ponto guardado
        // continua valendo depois dele.
        let mut text = String::from("/*\n");
        for _ in 0..(BLOCK * 2) {
            text.push_str("dentro\n");
        }
        text.push_str("*/\nfn x() {}\n");
        let mut highlighter = Highlighter::new(Some(Path::new("a.rs")), "");
        let first = buffer(&text);
        let last = first.len_lines() - 2;
        let spans = highlighter
            .spans(&first, last - 2..last + 1, FOREVER)
            .unwrap();
        assert_eq!(role_at(&spans[0], 0), Some(Role::Comment));
        assert_eq!(role_at(&spans[2], 0), Some(Role::Keyword));
        assert!(highlighter.checkpoints.len() >= 3);

        // Fechar o comentário no começo muda o resto do arquivo.
        let mut editor: rte_text::TextEditor<RopeStorage> =
            rte_text::TextEditor::from_text(&text, LineEnding::Lf, Default::default());
        editor.move_right(false);
        editor.delete_forward();
        editor.insert("/");
        let spans = highlighter
            .spans(editor.buffer(), last - 2..last, FOREVER)
            .unwrap();
        assert_eq!(role_at(&spans[0], 0), None, "{spans:?}");
    }

    #[test]
    fn a_short_budget_defers_and_catches_up() {
        let text = "fn a() {}\n".repeat(BLOCK * 10);
        let buffer = buffer(&text);
        let mut highlighter = Highlighter::new(Some(Path::new("a.rs")), "");
        let far = BLOCK * 9;
        assert!(
            highlighter
                .spans(&buffer, far..far + 2, Duration::ZERO)
                .is_none()
        );
        assert!(highlighter.pending());
        while !highlighter.catch_up(&buffer, Duration::from_millis(1)) {}
        assert!(!highlighter.pending());
        let spans = highlighter
            .spans(&buffer, far..far + 2, Duration::ZERO)
            .unwrap();
        assert_eq!(role_at(&spans[0], 0), Some(Role::Keyword));
    }

    #[test]
    fn an_edit_keeps_the_checkpoints_before_it() {
        let text = "fn a() {}\n".repeat(BLOCK * 5);
        let mut editor: rte_text::TextEditor<RopeStorage> =
            rte_text::TextEditor::from_text(&text, LineEnding::Lf, Default::default());
        let mut highlighter = Highlighter::new(Some(Path::new("a.rs")), "");
        let last = BLOCK * 5 - 2;
        highlighter
            .spans(editor.buffer(), last..last + 1, FOREVER)
            .unwrap();
        assert_eq!(highlighter.checkpoints.len(), 5);
        // Digitar no último bloco mantém os pontos anteriores e o da tela.
        editor.move_document_end(false);
        editor.insert("// x");
        highlighter
            .spans(editor.buffer(), last..last + 1, FOREVER)
            .unwrap();
        assert_eq!(highlighter.checkpoints.len(), 5);
        assert!(highlighter.view.is_some());
        // Uma edição no começo descarta tudo depois dela.
        editor.move_document_start(false);
        editor.insert("/*");
        highlighter.validate(editor.buffer());
        assert_eq!(highlighter.checkpoints.len(), 1);
        assert!(highlighter.view.is_none());
    }

    #[test]
    fn reset_forgets_the_analysis() {
        let mut highlighter = Highlighter::new(Some(Path::new("a.rs")), "");
        highlighter.spans(&buffer("/*\nx\n"), 0..2, FOREVER);
        highlighter.reset();
        // Outro buffer com a mesma revisão: sem o reset, o estado antigo valeria.
        let spans = highlighter.spans(&buffer("x\ny\n"), 0..2, FOREVER).unwrap();
        assert!(spans[1].is_empty());
    }

    #[test]
    fn detects_by_first_line_and_ignores_plain_text() {
        let highlighter = Highlighter::new(None, "#!/bin/bash\n");
        let language = highlighter.language().map(str::to_lowercase);
        assert!(
            language
                .as_deref()
                .is_some_and(|name| name.contains("bash")),
            "{language:?}"
        );
        let mut plain = Highlighter::new(Some(Path::new("notas.txt")), "");
        assert_eq!(plain.language(), None);
        assert_eq!(
            plain.spans(&buffer("a\nb\n"), 0..2, FOREVER).unwrap(),
            vec![Vec::new(), Vec::new()]
        );
    }

    #[test]
    fn huge_lines_turn_highlighting_off() {
        let text = format!("let a = \"{}\";\n", "x".repeat(MAX_LINE_BYTES + 1));
        let mut highlighter = Highlighter::new(Some(Path::new("a.rs")), "");
        let spans = highlighter.spans(&buffer(&text), 0..1, FOREVER).unwrap();
        assert!(spans[0].is_empty());
        assert_eq!(highlighter.language(), None);
    }
}
