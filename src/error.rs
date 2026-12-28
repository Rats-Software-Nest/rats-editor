//! Erros do executável `rte`.

use rte_core::{
    app::{InitializationError, StateError},
    error::{ArgumentError, ConfigurationError, ErrorCode},
};
use std::{error::Error, fmt, io};

/// Categorias retornadas pelo bootstrap do executável.
#[derive(Debug)]
pub enum AppError {
    Arguments(ArgumentError),
    Configuration(ConfigurationError),
    Initialization(InitializationError),
    State(StateError),
    /// O terminal falhou durante a execução da interface.
    Frontend(io::Error),
    /// A janela falhou (fonte, GPU ou servidor gráfico). A mensagem não traz
    /// caminhos: vem do `rats-wgpu` e de `gui::font`.
    Window(io::Error),
    Execution(io::Error),
}

impl AppError {
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Arguments(_) => 2,
            Self::Configuration(_)
            | Self::Initialization(_)
            | Self::State(_)
            | Self::Frontend(_)
            | Self::Window(_)
            | Self::Execution(_) => 1,
        }
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arguments(error) => write!(f, "{error}. Consulte rte --help."),
            Self::Configuration(error) => write!(f, "configuração de inicialização: {error}"),
            Self::Initialization(error) => write!(f, "inicialização: {error}"),
            Self::State(error) => write!(f, "estado do editor: {error}"),
            Self::Frontend(_) => f.write_str("falha no terminal durante a interface"),
            Self::Window(error) => write!(f, "falha na janela: {error}"),
            Self::Execution(_) => f.write_str("falha ao escrever na saída padrão"),
        }
    }
}

impl Error for AppError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(match self {
            Self::Arguments(error) => error,
            Self::Configuration(error) => error,
            Self::Initialization(error) => error,
            Self::State(error) => error,
            Self::Frontend(error) | Self::Window(error) => error,
            Self::Execution(error) => error,
        })
    }
}

impl ErrorCode for AppError {
    fn code(&self) -> &'static str {
        match self {
            Self::Arguments(error) => error.code(),
            Self::Configuration(error) => error.code(),
            Self::Initialization(error) => error.code(),
            Self::State(error) => error.code(),
            Self::Frontend(_) => "app.frontend-failed",
            Self::Window(_) => "app.window-failed",
            Self::Execution(_) => "app.output-failed",
        }
    }
}
