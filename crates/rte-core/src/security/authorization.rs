//! Autorização de operações externas (H.08).
//!
//! Processos (tarefas, formatadores, servidores de linguagem) e acessos à rede
//! só acontecem depois de uma autorização explícita, pedida uma vez por
//! operação. Não existe "permitir sempre": cada [`Grant`] vale para uma única
//! execução e é consumido ao ser usado.

use crate::{config::Permission, security::AuthorizationError};

/// Tipo de operação externa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OperationKind {
    /// Iniciar um processo. Obedece a `security.external-processes`.
    Process,
    /// Acessar a rede. Sempre pede autorização.
    Network,
}

/// Operação que precisa de autorização.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalOperation {
    pub kind: OperationKind,
    /// Programa ou destino, como o usuário verá no pedido.
    pub target: String,
    /// Motivo apresentado ao usuário, como "formatar ao salvar".
    pub purpose: String,
}

/// Identificador de um pedido, nunca reutilizado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AuthorizationId(u64);

/// Resultado de um pedido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Authorization {
    /// A configuração proíbe esse tipo de operação.
    Denied,
    /// Aguarda a resposta do usuário.
    Pending(AuthorizationId),
}

/// Autorização concedida para uma única execução.
///
/// Não implementa `Clone`: só quem a recebeu pode executar a operação, e uma
/// vez.
#[derive(Debug, PartialEq, Eq)]
pub struct Grant {
    operation: ExternalOperation,
}

impl Grant {
    pub fn operation(&self) -> &ExternalOperation {
        &self.operation
    }

    /// Consome a autorização no momento de executar.
    pub fn consume(self) -> ExternalOperation {
        self.operation
    }
}

/// Registro de pedidos de autorização.
///
/// Não implementa `Clone`: uma cópia permitiria conceder o mesmo pedido duas
/// vezes.
#[derive(Debug)]
pub struct Authorizer {
    processes: Permission,
    pending: Vec<(AuthorizationId, ExternalOperation)>,
    last_id: u64,
}

impl Authorizer {
    /// `processes` vem de `security.external-processes`.
    pub fn new(processes: Permission) -> Self {
        Self {
            processes,
            pending: Vec::new(),
            last_id: 0,
        }
    }

    /// Pede autorização para uma operação.
    pub fn request(&mut self, operation: ExternalOperation) -> Authorization {
        if operation.kind == OperationKind::Process && self.processes == Permission::Deny {
            return Authorization::Denied;
        }
        self.last_id += 1;
        let id = AuthorizationId(self.last_id);
        self.pending.push((id, operation));
        Authorization::Pending(id)
    }

    /// Aplica uma mudança de `security.external-processes`. Ao passar para
    /// `deny`, pedidos de processo pendentes são descartados e não podem mais
    /// ser concedidos.
    pub fn set_process_permission(&mut self, permission: Permission) {
        self.processes = permission;
        if permission == Permission::Deny {
            self.pending
                .retain(|(_, operation)| operation.kind != OperationKind::Process);
        }
    }

    /// Pedidos aguardando resposta, do mais antigo ao mais novo.
    pub fn pending(&self) -> impl Iterator<Item = (AuthorizationId, &ExternalOperation)> {
        self.pending.iter().map(|(id, op)| (*id, op))
    }

    /// O usuário autorizou o pedido.
    pub fn grant(&mut self, id: AuthorizationId) -> Result<Grant, AuthorizationError> {
        let operation = self.take(id)?;
        Ok(Grant { operation })
    }

    /// O usuário recusou o pedido.
    pub fn deny(&mut self, id: AuthorizationId) -> Result<(), AuthorizationError> {
        self.take(id).map(drop)
    }

    /// Descarta todos os pedidos, como ao fechar o workspace.
    pub fn cancel_all(&mut self) {
        self.pending.clear();
    }

    fn take(&mut self, id: AuthorizationId) -> Result<ExternalOperation, AuthorizationError> {
        let position = self
            .pending
            .iter()
            .position(|(other, _)| *other == id)
            .ok_or(AuthorizationError::UnknownRequest)?;
        Ok(self.pending.remove(position).1)
    }
}
