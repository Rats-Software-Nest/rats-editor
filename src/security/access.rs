//! Política de acesso a arquivos (H.03).
//!
//! O editor decide; quem acessa o disco informa os fatos (`FileFacts`) e
//! respeita a decisão. Abrir arquivos fora do workspace é normal num editor e
//! continua permitido; o que a política controla é seguir links simbólicos para
//! fora dele e abrir arquivos grandes sem aviso.

use super::paths;
use crate::{app::path::normalize, config::SecuritySettings, error::PathError};
use std::path::{Path, PathBuf};

/// Fatos sobre um arquivo, coletados por quem acessa o disco.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileFacts {
    pub size: u64,
    /// Destino absoluto e resolvido, quando o caminho é um link simbólico.
    pub symlink_target: Option<PathBuf>,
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
    /// Link simbólico que sai do workspace com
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
    workspace: Option<PathBuf>,
    follow_external_symlinks: bool,
    large_file_limit: u64,
}

impl AccessPolicy {
    /// `workspace` deve ser absoluto; um caminho relativo é ignorado.
    pub fn new(settings: &SecuritySettings, workspace: Option<&Path>) -> Self {
        Self {
            workspace: workspace.filter(|p| p.is_absolute()).map(normalize),
            follow_external_symlinks: settings.follow_external_symlinks,
            large_file_limit: u64::from(settings.large_file_limit_mib) * 1024 * 1024,
        }
    }

    /// Limite de arquivo grande, em bytes.
    pub fn large_file_limit(&self) -> u64 {
        self.large_file_limit
    }

    /// O caminho está dentro do workspace, comparando caminhos normalizados.
    /// Sem workspace, nada está dentro.
    pub fn inside_workspace(&self, path: &Path) -> bool {
        self.workspace
            .as_ref()
            .is_some_and(|root| normalize(path).starts_with(root))
    }

    /// Decide se um arquivo pode ser aberto.
    pub fn check_open(&self, path: &Path, facts: &FileFacts) -> AccessDecision {
        if let Err(denial) = self.check_link(path, facts.symlink_target.as_deref()) {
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

    /// Decide se um arquivo pode ser gravado. `symlink_target` é o destino
    /// quando o caminho já existe como link.
    pub fn check_save(&self, path: &Path, symlink_target: Option<&Path>) -> AccessDecision {
        match self.check_link(path, symlink_target) {
            Ok(()) => AccessDecision::Allow,
            Err(denial) => AccessDecision::Deny(denial),
        }
    }

    fn check_link(&self, path: &Path, target: Option<&Path>) -> Result<(), AccessDenial> {
        paths::validate(path).map_err(AccessDenial::InvalidPath)?;
        let Some(target) = target else {
            return Ok(());
        };
        paths::validate(target).map_err(AccessDenial::InvalidPath)?;
        // Um link dentro do workspace que aponta para fora dele é o caso
        // perigoso: abrir algo do projeto leria ou gravaria fora dele.
        let escapes = self.inside_workspace(path) && !self.inside_workspace(target);
        if escapes && !self.follow_external_symlinks {
            return Err(AccessDenial::ExternalSymlink);
        }
        Ok(())
    }
}
