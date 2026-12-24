//! Explorador lógico de arquivos (G.10).
//!
//! O explorador monta a árvore a partir de entradas fornecidas por quem lê o
//! sistema de arquivos; ele mesmo não acessa o disco. As entradas podem ser
//! atualizadas a qualquer momento sem perder diretórios expandidos nem a
//! seleção, desde que ainda existam.

use crate::app::EditorState;
use std::{
    collections::{BTreeMap, BTreeSet},
    ffi::OsString,
    path::{Path, PathBuf},
};

/// Tipo de entrada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    Directory,
    File,
}

/// Entrada informada ao explorador, relativa à raiz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub kind: EntryKind,
}

/// Linha visível do explorador.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// Caminho relativo à raiz.
    pub path: PathBuf,
    pub name: OsString,
    pub kind: EntryKind,
    /// Profundidade a partir de 0 para itens da raiz.
    pub depth: usize,
    pub expanded: bool,
    pub selected: bool,
    /// O arquivo está aberto no editor.
    pub open: bool,
    /// O arquivo aberto tem alterações não salvas.
    pub modified: bool,
}

/// Árvore de arquivos com expansão, filtro de ocultos e seleção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Explorer {
    root: PathBuf,
    /// Filhos de cada diretório, já com o tipo.
    children: BTreeMap<PathBuf, BTreeSet<(EntryKind, PathBuf)>>,
    expanded: BTreeSet<PathBuf>,
    selected: Option<PathBuf>,
    show_hidden: bool,
}

impl Explorer {
    /// Explorador da raiz `root`, que deve ser absoluta para casar com os
    /// documentos abertos.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            children: BTreeMap::new(),
            expanded: BTreeSet::new(),
            selected: None,
            show_hidden: false,
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Substitui as entradas. Caminhos absolutos ou com `..` são ignorados.
    /// Diretórios intermediários ausentes são criados. Expansões e seleção de
    /// caminhos que deixaram de existir são descartadas.
    pub fn set_entries(&mut self, entries: impl IntoIterator<Item = Entry>) {
        self.children.clear();
        for entry in entries {
            if !is_relative_inside(&entry.path) {
                continue;
            }
            if entry.kind == EntryKind::Directory {
                self.children.entry(entry.path.clone()).or_default();
            }
            let mut kind = entry.kind;
            let mut path = entry.path;
            loop {
                let parent = path.parent().map(Path::to_path_buf).unwrap_or_default();
                let added = self
                    .children
                    .entry(parent.clone())
                    .or_default()
                    .insert((kind, path.clone()));
                if parent.as_os_str().is_empty() || !added {
                    break;
                }
                kind = EntryKind::Directory;
                path = parent;
            }
        }
        let known: BTreeSet<_> = self
            .children
            .values()
            .flatten()
            .map(|(_, path)| path.clone())
            .collect();
        self.expanded.retain(|path| known.contains(path));
        if self
            .selected
            .as_ref()
            .is_some_and(|path| !known.contains(path))
        {
            self.selected = None;
        }
    }

    pub fn show_hidden(&self) -> bool {
        self.show_hidden
    }

    /// Mostra ou oculta entradas cujo nome começa com `.`.
    pub fn set_show_hidden(&mut self, show: bool) {
        self.show_hidden = show;
        if !show && self.selected.as_deref().is_some_and(is_hidden_path) {
            self.selected = None;
        }
    }

    /// Expande ou recolhe um diretório. Devolve `false` se não é diretório.
    pub fn toggle(&mut self, path: &Path) -> bool {
        if !self.children.contains_key(path) {
            return false;
        }
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_path_buf());
        }
        true
    }

    pub fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.contains(path)
    }

    /// Expande os diretórios até um caminho e o seleciona, como ao revelar o
    /// documento ativo. Devolve `false` se o caminho não está na árvore.
    pub fn reveal(&mut self, path: &Path) -> bool {
        if !self.contains(path) {
            return false;
        }
        let mut parent = path.parent();
        while let Some(dir) = parent.filter(|dir| !dir.as_os_str().is_empty()) {
            self.expanded.insert(dir.to_path_buf());
            parent = dir.parent();
        }
        if is_hidden_path(path) {
            self.show_hidden = true;
        }
        self.selected = Some(path.to_path_buf());
        true
    }

    pub fn selected(&self) -> Option<&Path> {
        self.selected.as_deref()
    }

    /// Move a seleção entre as linhas visíveis, sem dar a volta.
    pub fn move_selection(&mut self, delta: isize) {
        let rows = self.paths();
        if rows.is_empty() {
            return;
        }
        let current = self
            .selected
            .as_ref()
            .and_then(|selected| rows.iter().position(|path| path == selected));
        let next = match current {
            Some(index) => index.saturating_add_signed(delta).min(rows.len() - 1),
            None if delta < 0 => rows.len() - 1,
            None => 0,
        };
        self.selected = Some(rows[next].clone());
    }

    /// Linhas visíveis: diretórios antes de arquivos, nomes sem diferenciar
    /// maiúsculas, filhos só de diretórios expandidos.
    pub fn rows(&self, state: &EditorState) -> Vec<Row> {
        let mut rows = Vec::new();
        self.walk(Path::new(""), 0, &mut |path, kind, depth| {
            let absolute = self.root.join(path);
            let document = state.find_path(&absolute).and_then(|id| state.document(id));
            rows.push(Row {
                path: path.to_path_buf(),
                name: path.file_name().unwrap_or_default().to_os_string(),
                kind,
                depth,
                expanded: self.expanded.contains(path),
                selected: self.selected.as_deref() == Some(path),
                open: document.is_some(),
                modified: document.is_some_and(|d| d.is_modified()),
            });
        });
        rows
    }

    fn paths(&self) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        self.walk(Path::new(""), 0, &mut |path, _, _| {
            paths.push(path.to_path_buf())
        });
        paths
    }

    fn contains(&self, path: &Path) -> bool {
        let parent = path.parent().unwrap_or(Path::new(""));
        self.children
            .get(parent)
            .is_some_and(|set| set.iter().any(|(_, child)| child == path))
    }

    fn walk(&self, dir: &Path, depth: usize, visit: &mut impl FnMut(&Path, EntryKind, usize)) {
        let Some(children) = self.children.get(dir) else {
            return;
        };
        let mut children: Vec<_> = children
            .iter()
            .filter(|(_, path)| self.show_hidden || !is_hidden_path(path))
            .collect();
        children.sort_by_key(|(kind, path)| {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            (*kind, name.to_lowercase(), path.clone())
        });
        for (kind, path) in children {
            visit(path, *kind, depth);
            if *kind == EntryKind::Directory && self.expanded.contains(path) {
                self.walk(path, depth + 1, visit);
            }
        }
    }
}

fn is_relative_inside(path: &Path) -> bool {
    use std::path::Component;
    !path.as_os_str().is_empty() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

fn is_hidden_path(path: &Path) -> bool {
    path.components()
        .any(|c| c.as_os_str().as_encoded_bytes().starts_with(b"."))
}
