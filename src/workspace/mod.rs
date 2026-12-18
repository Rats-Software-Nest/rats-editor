use std::path::PathBuf;

/// Contexto de abertura entregue pelo CLI.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    /// Caminho original do arquivo ou diretório solicitado, sem acesso ao sistema de arquivos.
    pub target: Option<PathBuf>,
}
