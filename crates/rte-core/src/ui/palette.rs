//! Paleta de comandos (G.09).
//!
//! A paleta interpreta o prefixo da consulta como no catálogo funcional:
//! sem prefixo busca arquivos, `>` comandos, `@` símbolos do documento,
//! `#` símbolos do projeto, `:` linha, `?` ajuda e `/` conteúdo. Símbolos e
//! conteúdo dependem de `rats-lsp` e da busca; por enquanto não têm resultados.

use crate::{
    app::{DocumentId, EditorState},
    commands::{CommandId, CommandRegistry},
    security::paths,
};
use std::path::{Path, PathBuf};

/// O que a consulta procura, conforme o prefixo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Files,
    Commands,
    LocalSymbols,
    ProjectSymbols,
    Line,
    Help,
    Content,
}

impl PaletteKind {
    pub const ALL: [Self; 7] = [
        Self::Files,
        Self::Commands,
        Self::LocalSymbols,
        Self::ProjectSymbols,
        Self::Line,
        Self::Help,
        Self::Content,
    ];

    /// Prefixo que ativa o tipo; arquivos não têm prefixo.
    pub fn prefix(self) -> Option<char> {
        match self {
            Self::Files => None,
            Self::Commands => Some('>'),
            Self::LocalSymbols => Some('@'),
            Self::ProjectSymbols => Some('#'),
            Self::Line => Some(':'),
            Self::Help => Some('?'),
            Self::Content => Some('/'),
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::Files => "Arquivos abertos e recentes",
            Self::Commands => "Comandos",
            Self::LocalSymbols => "Símbolos do documento",
            Self::ProjectSymbols => "Símbolos do projeto",
            Self::Line => "Ir para linha",
            Self::Help => "Ajuda da paleta",
            Self::Content => "Buscar no conteúdo",
        }
    }

    /// Tipos que já produzem resultados. Os símbolos vêm do frontend (do
    /// servidor de linguagem); o conteúdo aguarda a biblioteca de busca.
    pub fn is_supported(self) -> bool {
        !matches!(self, Self::Content)
    }

    /// Tipos cujos itens o frontend fornece: o núcleo não os calcula.
    pub fn is_external(self) -> bool {
        matches!(self, Self::LocalSymbols | Self::ProjectSymbols)
    }

    fn parse(query: &str) -> (Self, &str) {
        Self::ALL
            .into_iter()
            .find_map(|kind| {
                let prefix = kind.prefix()?;
                query.strip_prefix(prefix).map(|rest| (kind, rest))
            })
            .unwrap_or((Self::Files, query))
    }
}

/// Ação produzida ao aceitar um item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteAction {
    /// Executar um comando. Se ele declara argumentos obrigatórios, o frontend
    /// deve pedi-los antes de executar.
    Command(CommandId),
    /// Ativar um documento aberto.
    Document(DocumentId),
    /// Abrir um caminho recente.
    Open(PathBuf),
    /// Ir para uma linha (e coluna) do documento ativo, contadas a partir de 1.
    GoToLine { line: u32, column: Option<u32> },
    /// Trocar a consulta pelo prefixo de outro tipo.
    SwitchKind(PaletteKind),
    /// Item fornecido pelo frontend (como um símbolo), pela posição na lista
    /// dele.
    Symbol(usize),
}

/// Resultado apresentado na paleta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub label: String,
    pub detail: String,
    pub action: PaletteAction,
}

/// Arquivos do workspace que a busca de arquivos também considera, relativos a
/// `root`. O núcleo não lê o disco: o frontend fornece a listagem.
#[derive(Debug, Clone, Copy)]
pub struct ProjectFiles<'a> {
    pub root: &'a Path,
    pub files: &'a [PathBuf],
}

/// Estado da paleta aberta: consulta e item selecionado.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Palette {
    query: String,
    selected: usize,
}

impl Palette {
    /// Paleta aberta com uma consulta inicial, como `>` para comandos.
    pub fn with_query(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            selected: 0,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn kind(&self) -> PaletteKind {
        PaletteKind::parse(&self.query).0
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Troca a consulta e volta a seleção ao primeiro item.
    pub fn set_query(&mut self, query: impl Into<String>) {
        self.query = query.into();
        self.selected = 0;
    }

    /// Move a seleção, dando a volta nas pontas. `count` é o total de itens.
    pub fn move_selection(&mut self, delta: isize, count: usize) {
        if count == 0 {
            self.selected = 0;
            return;
        }
        let count = count as isize;
        let current = (self.selected as isize).min(count - 1);
        self.selected = (current + delta).rem_euclid(count) as usize;
    }

    /// Resultados da consulta, do mais ao menos relevante.
    pub fn results(&self, state: &EditorState, registry: &CommandRegistry) -> Vec<PaletteItem> {
        self.results_with(state, registry, None)
    }

    /// Como [`Palette::results`], incluindo os arquivos do workspace na busca
    /// de arquivos (depois dos abertos e recentes, em empates).
    pub fn results_with(
        &self,
        state: &EditorState,
        registry: &CommandRegistry,
        project: Option<ProjectFiles<'_>>,
    ) -> Vec<PaletteItem> {
        let (kind, text) = PaletteKind::parse(&self.query);
        let text = text.trim();
        match kind {
            PaletteKind::Files => ranked(text, files(state, project)),
            PaletteKind::Commands => ranked(
                text,
                registry.available(state).map(|spec| {
                    let haystack = format!("{} {} {}", spec.name, spec.id, spec.keywords.join(" "));
                    let item = PaletteItem {
                        label: spec.name.to_owned(),
                        detail: format!("{} · {}", spec.category.name(), spec.id),
                        action: PaletteAction::Command(spec.id),
                    };
                    (haystack, item)
                }),
            ),
            PaletteKind::Line => line(text, state).into_iter().collect(),
            PaletteKind::Help => ranked(
                text,
                PaletteKind::ALL
                    .into_iter()
                    .filter(|&k| k != PaletteKind::Help)
                    .map(|k| {
                        let prefix = k.prefix().map(String::from).unwrap_or_default();
                        let label = format!("{prefix} {}", k.description()).trim().to_owned();
                        let detail = if k.is_supported() {
                            String::new()
                        } else {
                            "ainda indisponível".to_owned()
                        };
                        let item = PaletteItem {
                            label: label.clone(),
                            detail,
                            action: PaletteAction::SwitchKind(k),
                        };
                        (label, item)
                    }),
            ),
            PaletteKind::LocalSymbols | PaletteKind::ProjectSymbols | PaletteKind::Content => {
                Vec::new()
            }
        }
    }

    /// Ação do item selecionado, se houver resultados.
    pub fn accept(&self, state: &EditorState, registry: &CommandRegistry) -> Option<PaletteAction> {
        self.accept_with(state, registry, None)
    }

    /// Como [`Palette::accept`], com os arquivos do workspace.
    pub fn accept_with(
        &self,
        state: &EditorState,
        registry: &CommandRegistry,
        project: Option<ProjectFiles<'_>>,
    ) -> Option<PaletteAction> {
        let results = self.results_with(state, registry, project);
        let index = self.selected.min(results.len().checked_sub(1)?);
        results.into_iter().nth(index).map(|item| item.action)
    }
}

fn files(state: &EditorState, project: Option<ProjectFiles<'_>>) -> Vec<(String, PaletteItem)> {
    let open = state.tabs().into_iter().map(|tab| {
        let detail = state
            .document(tab.id)
            .and_then(|d| d.path())
            .map(paths::display)
            .unwrap_or_else(|| "aberto".to_owned());
        let item = PaletteItem {
            label: tab.title.clone(),
            detail,
            action: PaletteAction::Document(tab.id),
        };
        (tab.title, item)
    });
    let recent = state
        .recent()
        .iter()
        .filter(|path| state.find_path(path).is_none())
        .map(|path| {
            let name = path
                .file_name()
                .map(|name| paths::display(Path::new(name)))
                .unwrap_or_else(|| paths::display(path));
            let item = PaletteItem {
                label: name.clone(),
                detail: format!("recente · {}", paths::display(path)),
                action: PaletteAction::Open(path.clone()),
            };
            (format!("{name} {}", paths::display(path)), item)
        });
    let recent_keys: std::collections::HashSet<PathBuf> = state
        .recent()
        .iter()
        .map(|path| crate::paths::normalize(path))
        .collect();
    let known = |path: &Path| {
        state.find_path(path).is_some() || recent_keys.contains(&crate::paths::normalize(path))
    };
    let project = project
        .into_iter()
        .flat_map(|project| {
            project
                .files
                .iter()
                .map(move |relative| (relative, project.root.join(relative)))
        })
        .filter(|(_, path)| !known(path))
        .map(|(relative, path)| {
            let shown = paths::display(relative);
            let name = relative
                .file_name()
                .map(|name| paths::display(Path::new(name)))
                .unwrap_or_else(|| shown.clone());
            let item = PaletteItem {
                label: name.clone(),
                detail: shown.clone(),
                action: PaletteAction::Open(path),
            };
            (format!("{name} {shown}"), item)
        });
    open.chain(recent).chain(project).collect()
}

fn line(text: &str, state: &EditorState) -> Option<PaletteItem> {
    state.active()?;
    let (line, column) = match text.split_once(':') {
        Some((line, column)) => (line, Some(column)),
        None => (text, None),
    };
    let line: u32 = line.trim().parse().ok().filter(|&n| n > 0)?;
    let column = match column {
        Some(column) => Some(column.trim().parse().ok().filter(|&n: &u32| n > 0)?),
        None => None,
    };
    let label = match column {
        Some(column) => format!("Ir para a linha {line}, coluna {column}"),
        None => format!("Ir para a linha {line}"),
    };
    Some(PaletteItem {
        label,
        detail: String::new(),
        action: PaletteAction::GoToLine { line, column },
    })
}

/// Ordena os candidatos pela pontuação de [`fuzzy_score`], mantendo a ordem
/// original em empates. Candidatos que não combinam saem.
fn ranked(
    query: &str,
    candidates: impl IntoIterator<Item = (String, PaletteItem)>,
) -> Vec<PaletteItem> {
    let mut scored: Vec<_> = candidates
        .into_iter()
        .filter_map(|(haystack, item)| fuzzy_score(query, &haystack).map(|score| (score, item)))
        .collect();
    scored.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
    scored.into_iter().map(|(_, item)| item).collect()
}

/// Pontuação de busca aproximada: todos os caracteres da consulta precisam
/// aparecer em ordem, sem diferenciar maiúsculas. Caracteres seguidos e
/// inícios de palavra valem mais. Consulta vazia combina com tudo.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let query: Vec<char> = query.chars().flat_map(char::to_lowercase).collect();
    let mut score = 0;
    let mut wanted = query.iter().peekable();
    let mut previous: Option<char> = None;
    let mut matched_previous = false;
    for c in candidate.chars().flat_map(char::to_lowercase) {
        let Some(&&next) = wanted.peek() else { break };
        if c == next {
            wanted.next();
            score += 1;
            if matched_previous {
                score += 3;
            }
            if previous.is_none_or(|p| !p.is_alphanumeric()) {
                score += 5;
            }
            matched_previous = true;
        } else {
            matched_previous = false;
        }
        previous = Some(c);
    }
    wanted.peek().is_none().then_some(score)
}
