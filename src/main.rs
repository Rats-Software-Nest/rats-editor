#![forbid(unsafe_code)]

mod error;

use error::AppError;

use rats_editor::documents::Texts;
use rats_editor::gui;
use rats_editor::platform::{
    Directories, FsStore, logging,
    settings_files::{FileIssue, load_settings},
    startup::{self, Opened},
};
use rats_editor::tui::{self, Viewer};
use rte_core::{
    app::{IDENTITY, SessionId},
    cli::{self, Action, LaunchOptions},
    config::LoggingPolicy,
    diagnostics::LogContract,
    error::ErrorCode,
    frontend::Presentation,
};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

fn main() -> ExitCode {
    let result = cli::parse(env::args_os().skip(1))
        .map_err(AppError::Arguments)
        .and_then(|action| execute(action, &mut io::stdout().lock()));

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "rte: {error}");
            ExitCode::from(error.exit_code())
        }
    }
}

fn execute(action: Action, output: &mut impl Write) -> Result<(), AppError> {
    match action {
        Action::Help => writeln!(output, "{}", cli::HELP),
        Action::Version => writeln!(output, "{} {}", IDENTITY.executable, IDENTITY.version),
        Action::Launch(options) => return launch(options),
    }
    .and_then(|()| output.flush())
    .or_else(|error| match error.kind() {
        io::ErrorKind::BrokenPipe => Ok(()),
        _ => Err(AppError::Execution(error)),
    })
}

/// Lê configuração e sessão, liga os logs, abre os documentos e inicializa o
/// frontend. Os documentos são lidos antes do frontend porque só dependem do
/// disco; a sessão só é gravada num encerramento normal.
fn launch(options: LaunchOptions) -> Result<(), AppError> {
    let dirs = Directories::detect();
    let root = startup::workspace_for(&options);
    let loaded = match &dirs {
        Some(dirs) => load_settings(dirs, root.as_deref(), &options),
        None => load_settings(
            &Directories::under(std::path::Path::new("/nonexistent-rte")),
            root.as_deref(),
            &options,
        ),
    };
    let policy = LoggingPolicy::from_environment_with(&loaded.resolution.settings.logging)
        .map_err(AppError::Configuration)?;
    let session = SessionId::generate();
    let logger = match logging::start(&LogContract::new(&policy, session)) {
        Ok(logger) => Some(logger),
        Err(error) => {
            let _ = writeln!(
                io::stderr().lock(),
                "rte: aviso: {error}; seguindo sem logs"
            );
            None
        }
    };
    report_settings(&loaded);

    let result = (|| -> Result<(), AppError> {
        let mut app = startup::build(options, &loaded, policy, session, dirs.as_ref())
            .map_err(AppError::State)?;
        let access = startup::access_policy(&app, root.as_deref());
        let opened = startup::load_pending(&mut app.state, &mut FsStore::new(), &access)
            .map_err(AppError::State)?;
        let mut texts = Texts::new(&app.settings);
        for outcome in &opened {
            match outcome {
                Opened::Loaded(id, bytes) => {
                    texts.loaded(*id, bytes);
                    tracing::debug!(event = "document.loaded", "documento carregado")
                }
                Opened::Failed(_) => tracing::warn!(
                    event = "document.load-failed",
                    "falha ao carregar documento"
                ),
                Opened::Held(..) => {
                    tracing::info!(event = "document.held", "documento aguarda confirmação")
                }
            }
        }
        let mut chosen = None;
        app.start_with(|presentation| match presentation {
            Presentation::Tui if tui::available() => {
                chosen = Some(presentation);
                Ok(())
            }
            Presentation::Gui if gui::available() => {
                chosen = Some(presentation);
                Ok(())
            }
            other => Err(other),
        })
        .map_err(AppError::Initialization)?;
        // A sessão é gravada pelo frontend ao sair, antes de os documentos
        // serem fechados.
        let mut viewer = Viewer::new(app, texts, root.clone(), dirs.clone());
        viewer.enable_lsp(loaded.lsp_servers.clone());
        match chosen {
            Some(Presentation::Gui) => gui::run(viewer).map_err(AppError::Window),
            _ => tui::run(viewer).map_err(AppError::Frontend),
        }
    })();
    if let Err(error) = &result {
        tracing::error!(event = "app.failed", code = error.code(), "{error}");
    }
    if let Some(logger) = logger {
        let _ = logger.shutdown();
    }
    result
}

/// Registra o que foi ignorado na configuração, sem impedir a abertura.
fn report_settings(loaded: &rats_editor::platform::settings_files::LoadedSettings) {
    for issue in &loaded.file_issues {
        match issue {
            FileIssue::Unreadable { source, path } => tracing::warn!(
                event = "config.unreadable",
                source = ?source,
                path = %path.display(),
                "arquivo de configuração ignorado"
            ),
            FileIssue::UnsupportedValue { source, key } => tracing::warn!(
                event = "config.unsupported-value",
                source = ?source,
                key = key.as_str(),
                "valor de configuração com tipo não suportado"
            ),
            FileIssue::Lsp {
                source,
                key,
                reason,
            } => tracing::warn!(
                event = "config.lsp-invalid",
                source = ?source,
                key = key.as_str(),
                reason = *reason,
                "valor da seção [lsp] ignorado"
            ),
        }
    }
    for issue in &loaded.resolution.issues {
        tracing::warn!(
            event = "config.invalid",
            source = ?issue.source,
            key = issue.key.as_str(),
            code = issue.error.code(),
            "valor de configuração ignorado"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error;

    struct ClosedOutput(io::ErrorKind);

    impl Write for ClosedOutput {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(self.0, "/local/privado"))
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn execution_error_preserves_cause_without_printing_it() {
        let error = execute(
            Action::Version,
            &mut ClosedOutput(io::ErrorKind::PermissionDenied),
        )
        .unwrap_err();
        let source = error.source().unwrap().downcast_ref::<io::Error>().unwrap();
        assert_eq!(source.kind(), io::ErrorKind::PermissionDenied);
        assert!(!error.to_string().contains("/local/privado"));
        assert_eq!(error.exit_code(), 1);
    }

    #[test]
    fn early_pipe_close_is_normal() {
        assert!(execute(Action::Help, &mut ClosedOutput(io::ErrorKind::BrokenPipe)).is_ok());
    }
}
