//! Caminhos de documentos: normalização, duplicatas e nomes de abas (E.02, E.05 e E.08).

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Component, Path, PathBuf},
};

/// Normaliza um caminho sem acessar o sistema de arquivos.
///
/// Remove componentes `.` e resolve `..` contra o componente anterior. A
/// normalização é lexical: links simbólicos não são seguidos, então dois
/// caminhos que chegam ao mesmo arquivo por links diferentes continuam
/// distintos. Caminhos relativos não são completados com o diretório atual;
/// quem abre deve informar caminhos absolutos para que duplicatas sejam
/// reconhecidas entre formas relativas e absolutas.
pub fn normalize(path: &Path) -> PathBuf {
    let mut parts: Vec<Component<'_>> = Vec::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => match parts.last() {
                Some(Component::Normal(_)) => {
                    parts.pop();
                }
                // `..` na raiz continua na raiz.
                Some(Component::RootDir | Component::Prefix(_)) => {}
                _ => parts.push(component),
            },
            _ => parts.push(component),
        }
    }
    if parts.is_empty() {
        return PathBuf::from(".");
    }
    parts.iter().collect()
}

/// Nome do arquivo, ou o caminho inteiro quando não há nome final.
pub fn file_name(path: &Path) -> OsString {
    path.file_name()
        .map_or_else(|| path.as_os_str().to_owned(), ToOwned::to_owned)
}

/// Títulos de abas que distinguem arquivos de mesmo nome.
///
/// Cada caminho recebe o nome do arquivo. Quando dois ou mais caminhos têm o
/// mesmo nome, cada um ganha os diretórios mais próximos necessários para
/// diferenciá-los, como `mod.rs — app` e `mod.rs — modes`. Títulos usam
/// conversão com perdas para exibição; o caminho original fica intacto.
pub fn tab_titles(paths: &[Option<&Path>]) -> Vec<Option<String>> {
    let names: Vec<Option<OsString>> = paths.iter().map(|p| p.map(file_name)).collect();
    let mut groups: HashMap<&OsString, Vec<usize>> = HashMap::new();
    for (index, name) in names.iter().enumerate() {
        if let Some(name) = name {
            groups.entry(name).or_default().push(index);
        }
    }

    let mut titles: Vec<Option<String>> = names
        .iter()
        .map(|name| name.as_ref().map(|n| display(n)))
        .collect();
    for members in groups.values().filter(|members| members.len() > 1) {
        let parents: Vec<Vec<OsString>> = members
            .iter()
            .map(|&index| {
                let path = paths[index].expect("membro do grupo tem caminho");
                path.parent()
                    .map(|parent| {
                        parent
                            .components()
                            .rev()
                            .map(|c| c.as_os_str().to_owned())
                            .collect()
                    })
                    .unwrap_or_default()
            })
            .collect();
        let longest = parents.iter().map(Vec::len).max().unwrap_or(0);
        let depth = (1..=longest)
            .find(|&depth| {
                let suffixes: Vec<_> = parents.iter().map(|p| &p[..depth.min(p.len())]).collect();
                suffixes
                    .iter()
                    .enumerate()
                    .all(|(i, a)| suffixes.iter().skip(i + 1).all(|b| a != b))
            })
            .unwrap_or(longest);
        for (member, parent) in members.iter().zip(&parents) {
            if depth == 0 || parent.is_empty() {
                continue;
            }
            let context: Vec<String> = parent[..depth.min(parent.len())]
                .iter()
                .rev()
                .map(|c| display(c))
                .collect();
            if let Some(title) = &mut titles[*member] {
                title.push_str(" — ");
                title.push_str(&context.join("/"));
            }
        }
    }
    titles
}

/// Texto sem perdas de um nome, escapando bytes que não são UTF-8 (H.06).
fn display(name: &std::ffi::OsStr) -> String {
    crate::security::paths::display(Path::new(name))
}
