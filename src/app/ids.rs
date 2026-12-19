//! Identificadores de documentos e sessões (B.04).

use std::{
    fmt, process,
    time::{SystemTime, UNIX_EPOCH},
};

/// Identifica um documento aberto durante uma sessão.
///
/// O valor é atribuído pelo estado central, cresce a cada abertura e nunca é
/// reutilizado na mesma sessão, nem depois que o documento é fechado. Ele não é
/// persistido: uma sessão restaurada recebe identificadores novos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DocumentId(u64);

impl DocumentId {
    /// Valor numérico, útil para diagnóstico.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for DocumentId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "documento {}", self.0)
    }
}

/// Identifica uma execução do editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SessionId(u64);

impl SessionId {
    /// Cria um identificador com um valor escolhido pelo chamador, como em testes.
    pub fn from_raw(value: u64) -> Self {
        Self(value)
    }

    /// Gera um identificador a partir do relógio e do PID do processo.
    ///
    /// O valor distingue execuções em diagnósticos. Ele não é um segredo nem
    /// garante unicidade global.
    pub fn generate() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos() as u64);
        Self(nanos ^ (u64::from(process::id()) << 32))
    }

    /// Valor numérico, útil para diagnóstico.
    pub fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for SessionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sessão {:016x}", self.0)
    }
}

/// Gerador monotônico de [`DocumentId`].
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct DocumentIds {
    last: u64,
}

impl DocumentIds {
    pub(crate) fn next(&mut self) -> DocumentId {
        // 2^64 aberturas numa única sessão não são alcançáveis na prática; saturar
        // reutilizaria identificadores, o que é pior do que interromper.
        self.last = self
            .last
            .checked_add(1)
            .expect("identificadores de documento esgotados");
        DocumentId(self.last)
    }
}
