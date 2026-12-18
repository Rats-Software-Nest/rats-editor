use crate::{error::ArgumentError, frontend::Presentation, keymap::Keymap, modes::Mode};
use std::{ffi::OsString, path::PathBuf};

pub const HELP: &str =
    "rats-editor (rte) — fundação do editor de texto e código do ecossistema rats

Uso: rte [OPÇÕES] [CAMINHO]

Modos de interface (escolha um):
  -m, --minimal   Minimalista, com conteúdo e cursor em destaque (padrão)
  -f, --focus     Foco, para edição com contexto discreto
  -d, --dev       Desenvolvimento, para trabalhar com código
  -w, --write     Escrita, para textos e documentação
  -r, --review    Revisão, para examinar alterações
  -t, --worktree  Worktree, para trabalho em branches separadas
  -b, --debug     Depuração, para inspecionar uma execução
  -a, --assist    Assistido, para trabalho acompanhado por IA

Opções:
      --tui               Seleciona o frontend de terminal (padrão)
      --gui               Seleciona o frontend de janela
      --keymap PERFIL     classic (padrão), vim, helix, emacs ou custom
  -h, --help              Exibe a ajuda
  -V, --version           Exibe a versão
      --                  Encerra as opções

Exemplos de seleção no lançamento:
  rte .
  rte -m --tui arquivo.txt
  rte --write --gui --keymap helix notas.md
  rte -- -arquivo.txt

A Fase A valida a seleção e prepara a inicialização. Abrir e editar arquivos exige
os frontends, ainda indisponíveis.";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    pub mode: Option<Mode>,
    pub presentation: Option<Presentation>,
    pub keymap: Option<Keymap>,
    pub path: Option<PathBuf>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    Version,
    Launch(LaunchOptions),
}

fn set_once<T>(slot: &mut Option<T>, value: T, group: &'static str) -> Result<(), ArgumentError> {
    if slot.is_some() {
        return Err(ArgumentError::Conflict(group));
    }
    *slot = Some(value);
    Ok(())
}

fn parse_keymap(value: Option<&str>) -> Result<Keymap, ArgumentError> {
    if value == Some("") {
        return Err(ArgumentError::MissingValue("--keymap"));
    }
    value
        .and_then(Keymap::parse)
        .ok_or(ArgumentError::InvalidKeymap)
}

/// Interpreta argumentos após o nome do executável, preservando o caminho nativo.
pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Action, ArgumentError> {
    let mut args = args.into_iter().enumerate().peekable();
    let mut options = LaunchOptions::default();
    let mut positional_only = false;

    while let Some((index, arg)) = args.next() {
        if !positional_only && arg.as_encoded_bytes().starts_with(b"-") && arg != "-" {
            let flag = arg.to_str().ok_or(ArgumentError::UnknownOption {
                position: index + 1,
            })?;
            if let Some(mode) = Mode::from_flag(flag) {
                set_once(&mut options.mode, mode, "modo")?;
                continue;
            }

            match flag {
                "--" => positional_only = true,
                "--help" | "-h" => return Ok(Action::Help),
                "--version" | "-V" => return Ok(Action::Version),
                "--tui" => set_once(&mut options.presentation, Presentation::Tui, "frontend")?,
                "--gui" => set_once(&mut options.presentation, Presentation::Gui, "frontend")?,
                "--keymap" => {
                    let (_, value) = args
                        .next_if(|(_, value)| !value.as_encoded_bytes().starts_with(b"-"))
                        .ok_or(ArgumentError::MissingValue("--keymap"))?;
                    set_once(&mut options.keymap, parse_keymap(value.to_str())?, "perfil")?;
                }
                _ => {
                    let value =
                        flag.strip_prefix("--keymap=")
                            .ok_or(ArgumentError::UnknownOption {
                                position: index + 1,
                            })?;
                    set_once(&mut options.keymap, parse_keymap(Some(value))?, "perfil")?;
                }
            }
            continue;
        }

        if options.path.is_some() {
            return Err(ArgumentError::ExtraPath);
        }
        options.path = Some(PathBuf::from(arg));
    }

    Ok(Action::Launch(options))
}
