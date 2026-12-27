//! Identificação de `rte` no ecossistema rats.
//!
//! Fica fora de [`app`](crate::app) para que configuração e diagnóstico possam
//! usá-la sem depender do estado da aplicação.

/// Identificação da aplicação no ecossistema (B.01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// Nome do projeto e do pacote.
    pub name: &'static str,
    /// Nome do executável.
    pub executable: &'static str,
    /// Versão declarada no manifesto do workspace, compartilhada por todos os crates.
    pub version: &'static str,
    /// Segmento usado nos diretórios `rats/<aplicação>` de estado e configuração.
    pub directory: &'static str,
}

/// Identificação de `rte`.
pub const IDENTITY: Identity = Identity {
    name: "rats-editor",
    executable: "rte",
    version: env!("CARGO_PKG_VERSION"),
    directory: "rats-editor",
};
