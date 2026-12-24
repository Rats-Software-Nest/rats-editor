//! Segurança (Frente H): caminhos, acesso a arquivos e autorização de
//! operações externas.

mod access;
mod authorization;
pub mod paths;

pub use access::{
    AccessConcern, AccessDecision, AccessDenial, AccessPolicy, FileFacts, WorkspaceRoot,
};
pub use authorization::{
    Authorization, AuthorizationId, Authorizer, ExternalOperation, Grant, OperationKind,
};
