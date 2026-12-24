//! Política de acesso a arquivos (H.03).
//!
//! O editor decide; quem acessa o disco informa os fatos (`FileFacts`) e
//! respeita a decisão. Abrir arquivos fora do workspace é normal num editor e
//! continua permitido; o que a política controla é chegar a um arquivo de fora
//! por um caminho de dentro do workspace (links simbólicos em qualquer
//! componente) e abrir arquivos grandes sem aviso.

use super::paths;
use crate::{app::path::normalize, config::SecuritySettings, error::PathError};
use std::path::{Path, PathBuf};

/// Raiz do workspace: o caminho como foi aberto e o mesmo caminho com todos
/// os links resolvidos (`fs::canonicalize`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceRoot {
    pub path: PathBuf,
    pub resolved: PathBuf,
}

/// Fatos sobre um arquivo, coletados por quem acessa o disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    pub size: u64,
    /// Caminho com todos os componentes resolvidos (`fs::canonicalize`).
    pub resolved: PathBuf,
}

/// Motivo para pedir confirmação antes de prosseguir.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessConcern {
    /// O arquivo passa do limite de `security.large-file-limit-mib`.
    LargeFile { size: u64, limit: u64 },
}

/// Motivo de recusa.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDenial {
    InvalidPath(PathError),
    /// Caminho dentro do workspace que, resolvido, sai dele, com
    /// `security.follow-external-symlinks` desligado.
    ExternalSymlink,
}

/// Decisão sobre uma operação de arquivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccessDecision {
    Allow,
    /// Prosseguir só depois de o usuário confirmar.
    Confirm(AccessConcern),
    Deny(AccessDenial),
}

/// Política derivada de [`SecuritySettings`] e da raiz do workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessPolicy {
    workspace: Option<WorkspaceRoot>,
    follow_external_symlinks: bool,
    large_file_limit: u64,
}

impl AccessPolicy {
    /// Uma raiz com caminho relativo é ignorada.
    pub fn new(settings: &SecuritySettings, workspace: Option<&WorkspaceRoot>) -> Self {
        Self {
            workspace: workspace
                .filter(|root| root.path.is_absolute() && root.resolved.is_absolute())
                .map(|root| WorkspaceRoot {
                    path: normalize(&root.path),
                    resolved: normalize(&root.resolved),
                }),
            follow_external_symlinks: settings.follow_external_symlinks,
            large_file_limit: u64::from(settings.large_file_limit_mib) * 1024 * 1024,
        }
    }

    /// Limite de arquivo grande, em bytes.
    pub fn large_file_limit(&self) -> u64 {
        self.large_file_limit
    }

    /// O caminho, como foi pedido, está dentro do workspace, alcançado pela
    /// raiz aberta ou pela raiz resolvida. A comparação é lexical, com `.` e
    /// `..` resolvidos. Sem workspace, nada está dentro.
    pub fn inside_workspace(&self, path: &Path) -> bool {
        let path = normalize(path);
        self.workspace
            .as_ref()
            .is_some_and(|root| path.starts_with(&root.path) || path.starts_with(&root.resolved))
    }

    /// Decide se um arquivo pode ser aberto.
    pub fn check_open(&self, path: &Path, facts: &FileFacts) -> AccessDecision {
        if let Err(denial) = self.check_resolved(path, &facts.resolved) {
            return AccessDecision::Deny(denial);
        }
        if facts.size > self.large_file_limit {
            return AccessDecision::Confirm(AccessConcern::LargeFile {
                size: facts.size,
                limit: self.large_file_limit,
            });
        }
        AccessDecision::Allow
    }

    /// Decide se um arquivo pode ser gravado. Para um arquivo que ainda não
    /// existe, `resolved` é o diretório pai resolvido seguido do nome.
    pub fn check_save(&self, path: &Path, resolved: &Path) -> AccessDecision {
        match self.check_resolved(path, resolved) {
            Ok(()) => AccessDecision::Allow,
            Err(denial) => AccessDecision::Deny(denial),
        }
    }

    fn check_resolved(&self, path: &Path, resolved: &Path) -> Result<(), AccessDenial> {
        paths::validate(path).map_err(AccessDenial::InvalidPath)?;
        paths::validate(resolved).map_err(AccessDenial::InvalidPath)?;
        let Some(root) = &self.workspace else {
            return Ok(());
        };
        // O caso perigoso é um caminho do projeto que, por um link em qualquer
        // componente, leva para fora dele.
        let escapes =
            self.inside_workspace(path) && !normalize(resolved).starts_with(&root.resolved);
        if escapes && !self.follow_external_symlinks {
            return Err(AccessDenial::ExternalSymlink);
        }
        Ok(())
    }
}
