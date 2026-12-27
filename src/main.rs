#![forbid(unsafe_code)]

mod error;

use error::AppError;

use rte_core::{
    app::{Application, IDENTITY, SessionId},
    cli::{self, Action},
    config::{LoggingPolicy, Settings},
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
        Action::Launch(options) => {
            // Sem arquivos ainda: a leitura da configuração do usuário e do
            // workspace chega com a integração do rats-config.
            let settings = Settings::default();
            let logging = LoggingPolicy::from_environment_with(&settings.logging)
                .map_err(AppError::Configuration)?;
            let mut app =
                Application::configured(options, settings, logging, SessionId::generate());
            return app.start().map_err(AppError::Initialization);
        }
    }
    .and_then(|()| output.flush())
    .or_else(|error| match error.kind() {
        io::ErrorKind::BrokenPipe => Ok(()),
        _ => Err(AppError::Execution(error)),
    })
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
