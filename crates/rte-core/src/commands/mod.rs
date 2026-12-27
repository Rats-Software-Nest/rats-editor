//! Comandos do editor: identificação, registro, metadados, argumentos,
//! disponibilidade, execução e contrato de histórico (Frente D).
//!
//! Os metadados seguem os campos do registro universal aprovado para o
//! `rats-actions` (ID, nome, descrição, categoria, palavras-chave, argumentos,
//! contexto, confirmação, reversibilidade), para que o catálogo possa ser
//! exposto à biblioteca quando ela existir. Ícones e atalhos ficam com
//! `rats-assets` e `rats-input`.

mod builtin;

use crate::{
    app::StateError,
    app::{Confirmation, DocumentId, EditorState, Lifecycle},
    modes::{Mode, ModeSwitch, Region},
};
use std::{error::Error, fmt, path::PathBuf};

pub use builtin::ids;

/// Identificador estável de comando, no formato `categoria.ação` (D.01).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CommandId(&'static str);

impl CommandId {
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    pub fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for CommandId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// Agrupamento apresentado na paleta e na documentação (D.04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Application,
    Document,
    Navigation,
    Mode,
    Layout,
    Dialog,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Self::Application => "Aplicação",
            Self::Document => "Documento",
            Self::Navigation => "Navegação",
            Self::Mode => "Modo",
            Self::Layout => "Layout",
            Self::Dialog => "Diálogo",
        }
    }
}

/// Tipo aceito por um argumento (D.05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentKind {
    Path,
    Document,
    Mode,
    Region,
}

/// Declaração de um argumento de comando.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArgumentSpec {
    pub name: &'static str,
    pub kind: ArgumentKind,
    /// Argumentos opcionais têm um padrão descrito em `description`.
    pub required: bool,
    pub description: &'static str,
}

/// Valor de argumento já interpretado. A conversão do texto digitado pertence
/// à paleta e ao futuro `rats-completion`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Argument {
    Path(PathBuf),
    Document(DocumentId),
    Mode(Mode),
    Region(Region),
}

impl Argument {
    pub fn kind(&self) -> ArgumentKind {
        match self {
            Self::Path(_) => ArgumentKind::Path,
            Self::Document(_) => ArgumentKind::Document,
            Self::Mode(_) => ArgumentKind::Mode,
            Self::Region(_) => ArgumentKind::Region,
        }
    }
}

/// Metadados de um comando (D.03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandSpec {
    pub id: CommandId,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    /// Termos extras para busca na paleta.
    pub keywords: &'static [&'static str],
    pub arguments: &'static [ArgumentSpec],
    /// O comando pode pedir confirmação antes de descartar trabalho.
    pub may_confirm: bool,
    /// O comando registra um inverso no histórico quando muda o estado.
    pub reversible: bool,
}

/// Motivo pelo qual um comando não pode ser executado agora (D.06).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unavailable {
    /// A aplicação foi encerrada.
    Closed,
    /// Não há documentos abertos.
    NoDocuments,
    /// A navegação exige mais de um documento.
    SingleDocument,
    /// Nenhum documento falhou ao carregar.
    NoFailedDocument,
    /// Não há confirmação pendente.
    NoPendingConfirmation,
    /// O modo pedido já é o corrente.
    AlreadyInMode,
    /// Nenhum documento tem mudança externa pendente.
    NoExternalChange,
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Closed => "a aplicação já foi encerrada",
            Self::NoDocuments => "não há documentos abertos",
            Self::SingleDocument => "há apenas um documento aberto",
            Self::NoFailedDocument => "nenhum documento falhou ao carregar",
            Self::NoPendingConfirmation => "não há confirmação pendente",
            Self::AlreadyInMode => "esse já é o modo corrente",
            Self::NoExternalChange => "nenhum documento foi alterado fora do editor",
        })
    }
}

/// Pedido de execução: comando e argumentos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub id: CommandId,
    pub arguments: Vec<Argument>,
}

impl Invocation {
    pub fn new(id: CommandId) -> Self {
        Self {
            id,
            arguments: Vec::new(),
        }
    }

    pub fn with(mut self, argument: Argument) -> Self {
        self.arguments.push(argument);
        self
    }
}

/// Resultado observável de um comando (D.07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// O estado mudou como pedido.
    Done,
    /// Um documento foi aberto ou criado e passou a ser o ativo.
    Opened(DocumentId),
    /// O documento ativo mudou.
    Activated(DocumentId),
    /// O modo mudou ou permaneceu o mesmo.
    ModeSwitched(ModeSwitch),
    /// A operação aguarda confirmação do usuário.
    NeedsConfirmation(Confirmation),
    /// O usuário cancelou a operação pendente.
    Cancelled,
}

/// Entrada de histórico de comandos (D.11).
///
/// Descreve o que foi executado e, para comandos reversíveis, a invocação que
/// desfaz o efeito. O histórico de edição textual (undo/redo) pertence ao
/// `rats-text`; este registro cobre apenas comandos sobre o estado do editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    pub invocation: Invocation,
    pub inverse: Option<Invocation>,
}

/// Execução concluída: resultado e entrada de histórico, quando o estado mudou.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Executed {
    pub outcome: Outcome,
    pub history: Option<HistoryEntry>,
}

/// Erro de execução de comando (D.12).
///
/// Nenhum erro altera o estado, com uma exceção herdada da Frente B:
/// `State(StaleConfirmation)` descarta a confirmação desatualizada, para que o
/// usuário veja um novo pedido com a situação atual.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommandError {
    UnknownCommand(CommandId),
    Unavailable(CommandId, Unavailable),
    MissingArgument(CommandId, &'static str),
    WrongArgumentKind(CommandId, &'static str),
    TooManyArguments(CommandId),
    State(StateError),
}

impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownCommand(id) => write!(f, "comando desconhecido: {id}"),
            Self::Unavailable(id, reason) => write!(f, "{id} indisponível: {reason}"),
            Self::MissingArgument(id, name) => write!(f, "{id}: falta o argumento {name}"),
            Self::WrongArgumentKind(id, name) => {
                write!(f, "{id}: tipo inválido para o argumento {name}")
            }
            Self::TooManyArguments(id) => write!(f, "{id}: argumentos excedentes"),
            Self::State(error) => error.fmt(f),
        }
    }
}

impl Error for CommandError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::State(error) => Some(error),
            _ => None,
        }
    }
}

impl From<StateError> for CommandError {
    fn from(error: StateError) -> Self {
        Self::State(error)
    }
}

/// Registro dos comandos disponíveis no editor (D.02).
#[derive(Debug, Clone)]
pub struct CommandRegistry {
    commands: Vec<builtin::Command>,
}

/// Tentativa de registrar um ID já existente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuplicateCommand(pub CommandId);

impl CommandRegistry {
    /// Registro com os comandos nativos do editor.
    pub fn builtin() -> Self {
        let mut registry = Self {
            commands: Vec::new(),
        };
        for command in builtin::catalog() {
            registry
                .register(command)
                .expect("o catálogo nativo não repete IDs");
        }
        registry
    }

    fn register(&mut self, command: builtin::Command) -> Result<(), DuplicateCommand> {
        if self.get(command.spec.id).is_some() {
            return Err(DuplicateCommand(command.spec.id));
        }
        self.commands.push(command);
        Ok(())
    }

    /// Metadados de um comando.
    pub fn get(&self, id: CommandId) -> Option<&CommandSpec> {
        self.find(id).map(|command| &command.spec)
    }

    /// Todos os comandos, na ordem de registro.
    pub fn specs(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.iter().map(|command| &command.spec)
    }

    pub fn by_category(&self, category: Category) -> impl Iterator<Item = &CommandSpec> {
        self.specs().filter(move |spec| spec.category == category)
    }

    /// Disponibilidade do comando no estado atual.
    pub fn availability(
        &self,
        state: &EditorState,
        id: CommandId,
    ) -> Result<Result<(), Unavailable>, CommandError> {
        let command = self.find(id).ok_or(CommandError::UnknownCommand(id))?;
        Ok(availability(state, command))
    }

    /// Comandos executáveis agora, para a paleta.
    pub fn available<'a>(
        &'a self,
        state: &'a EditorState,
    ) -> impl Iterator<Item = &'a CommandSpec> {
        self.commands
            .iter()
            .filter(move |command| availability(state, command).is_ok())
            .map(|command| &command.spec)
    }

    /// Valida e executa uma invocação.
    ///
    /// A ordem é: comando conhecido, disponibilidade, argumentos, execução. Se
    /// qualquer etapa falhar, o estado não muda, salvo a exceção descrita em
    /// [`CommandError`].
    pub fn execute(
        &self,
        state: &mut EditorState,
        invocation: Invocation,
    ) -> Result<Executed, CommandError> {
        let command = self
            .find(invocation.id)
            .ok_or(CommandError::UnknownCommand(invocation.id))?;
        availability(state, command)
            .map_err(|reason| CommandError::Unavailable(invocation.id, reason))?;
        validate(&command.spec, &invocation.arguments)?;
        builtin::run(command, state, invocation)
    }

    fn find(&self, id: CommandId) -> Option<&builtin::Command> {
        self.commands.iter().find(|command| command.spec.id == id)
    }
}

fn availability(state: &EditorState, command: &builtin::Command) -> Result<(), Unavailable> {
    if state.lifecycle() == Lifecycle::Closed {
        return Err(Unavailable::Closed);
    }
    builtin::availability(state, command)
}

fn validate(spec: &CommandSpec, arguments: &[Argument]) -> Result<(), CommandError> {
    if arguments.len() > spec.arguments.len() {
        return Err(CommandError::TooManyArguments(spec.id));
    }
    for (index, declared) in spec.arguments.iter().enumerate() {
        match arguments.get(index) {
            Some(argument) if argument.kind() != declared.kind => {
                return Err(CommandError::WrongArgumentKind(spec.id, declared.name));
            }
            None if declared.required => {
                return Err(CommandError::MissingArgument(spec.id, declared.name));
            }
            _ => {}
        }
    }
    Ok(())
}

impl crate::error::ErrorCode for CommandError {
    fn code(&self) -> &'static str {
        match self {
            Self::UnknownCommand(_) => "command.unknown",
            Self::Unavailable(..) => "command.unavailable",
            Self::MissingArgument(..) => "command.missing-argument",
            Self::WrongArgumentKind(..) => "command.wrong-argument-kind",
            Self::TooManyArguments(_) => "command.too-many-arguments",
            Self::State(error) => error.code(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_rejects_duplicate_ids() {
        let mut registry = CommandRegistry::builtin();
        let count = registry.specs().count();
        let duplicate = builtin::catalog().remove(0);
        let id = duplicate.spec.id;
        assert_eq!(registry.register(duplicate), Err(DuplicateCommand(id)));
        assert_eq!(registry.specs().count(), count);
    }
}
