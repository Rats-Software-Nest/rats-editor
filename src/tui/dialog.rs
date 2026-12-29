//! Diálogos da TUI (K.07).
//!
//! Confirmações destrutivas, "Salvar como", substituição de arquivo e
//! conflito ao salvar aparecem numa caixa no meio da tela, por cima do
//! texto. Enquanto um diálogo está aberto, as teclas vão só para ele:
//! Tab, Shift+Tab e as setas escolhem o botão, Enter aciona o escolhido e
//! Esc cancela. Nas confirmações destrutivas o botão escolhido de início é
//! sempre o que cancela, e Enter segurado nunca aciona nada.

use super::{Viewer, keys};
use crate::lsp::StartRequest;
use crate::tui::keys::Action;
use rats_input::{Chord, Key};
use rte_core::{
    app::{ConfirmationToken, Decision, DocumentId, ExternalResolution},
    security::AccessDecision,
    ui::Dialog,
};
use std::path::PathBuf;

/// Diálogo aberto e o botão escolhido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DialogState {
    pub kind: Modal,
    pub selected: usize,
}

/// Tipos de diálogo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Modal {
    /// Confirmação destrutiva pendente no estado central. Um novo toque no
    /// atalho que a pediu também confirma o descarte.
    Confirm {
        token: ConfirmationToken,
        trigger: Action,
    },
    /// Caminho para gravar um documento.
    SaveAs {
        document: DocumentId,
        input: String,
        error: Option<String>,
    },
    /// O destino do "Salvar como" já existe.
    Replace {
        document: DocumentId,
        input: String,
        path: PathBuf,
    },
    /// O arquivo mudou fora do editor e não foi gravado.
    Conflict { document: DocumentId },
    /// Substituir no projeto (L.4): linhas com resultado e arquivos marcados.
    ProjectReplace { lines: usize, files: usize },
    /// Autorizar a execução de um servidor de linguagem (N.1).
    StartServer(StartRequest),
    /// Novo nome do símbolo sob o cursor (N.4).
    Rename {
        document: DocumentId,
        revision: u64,
        input: String,
        error: Option<String>,
    },
}

/// O que o desenho precisa para mostrar um diálogo.
pub(crate) struct DialogView {
    pub title: String,
    pub message: String,
    pub input: Option<String>,
    pub error: Option<String>,
    pub buttons: Vec<&'static str>,
    pub selected: usize,
    /// Botão que descarta ou substitui, desenhado com a cor de aviso.
    pub destructive: Option<usize>,
}

impl Viewer {
    /// Pergunta se o servidor de linguagem pode ser iniciado, com "Agora não"
    /// escolhido.
    pub(super) fn open_start_server(&mut self, request: StartRequest) {
        self.dialog = Some(DialogState {
            kind: Modal::StartServer(request),
            selected: 1,
        });
    }

    /// Abre a confirmação de um descarte com "Cancelar" escolhido.
    pub(super) fn open_confirm(&mut self, token: ConfirmationToken, trigger: Action) {
        self.message = None;
        let selected = self
            .app
            .state
            .pending_confirmation()
            .map_or(1, |confirmation| {
                Dialog::confirmation(confirmation, &self.app.state).default_button
            });
        self.dialog = Some(DialogState {
            kind: Modal::Confirm { token, trigger },
            selected,
        });
    }

    pub(super) fn open_save_as(&mut self, document: DocumentId, input: String) {
        self.dialog = Some(DialogState {
            kind: Modal::SaveAs {
                document,
                input,
                error: None,
            },
            selected: 0,
        });
    }

    pub(super) fn open_conflict(&mut self, document: DocumentId) {
        self.dialog = Some(DialogState {
            kind: Modal::Conflict { document },
            selected: 2,
        });
    }

    /// Conteúdo do diálogo aberto.
    pub(crate) fn dialog_view(&self) -> Option<DialogView> {
        let dialog = self.dialog.as_ref()?;
        let view = match &dialog.kind {
            Modal::Confirm { .. } => {
                let confirmation = self.app.state.pending_confirmation()?;
                let content = Dialog::confirmation(confirmation, &self.app.state);
                DialogView {
                    title: content.title,
                    message: content.message,
                    input: None,
                    error: None,
                    buttons: content.buttons.iter().map(|button| button.label).collect(),
                    selected: dialog.selected,
                    destructive: Some(0),
                }
            }
            Modal::SaveAs { input, error, .. } => DialogView {
                title: "Salvar como".into(),
                message: "Caminho do arquivo, relativo à pasta do projeto:".into(),
                input: Some(input.clone()),
                error: error.clone(),
                buttons: vec!["Salvar", "Cancelar"],
                selected: dialog.selected,
                destructive: None,
            },
            Modal::Replace { path, .. } => DialogView {
                title: "Substituir arquivo".into(),
                message: format!(
                    "{} já existe. Substituir apaga o conteúdo atual dele.",
                    super::text::sanitize(&path.display().to_string())
                ),
                input: None,
                error: None,
                buttons: vec!["Substituir", "Cancelar"],
                selected: dialog.selected,
                destructive: Some(0),
            },
            Modal::Rename { input, error, .. } => DialogView {
                title: "Renomear símbolo".into(),
                message: "Novo nome (o servidor de linguagem troca todos os usos):".into(),
                input: Some(input.clone()),
                error: error.clone(),
                buttons: vec!["Renomear", "Cancelar"],
                selected: dialog.selected,
                destructive: None,
            },
            Modal::StartServer(request) => DialogView {
                title: "Servidor de linguagem".into(),
                message: format!(
                    "Iniciar {} ({}) para mostrar diagnósticos neste projeto? Ele roda com as suas permissões e lê os arquivos do projeto. A autorização vale só para esta execução.",
                    request.server,
                    super::text::sanitize(&request.program.display().to_string())
                ),
                input: None,
                error: None,
                buttons: vec!["Iniciar", "Agora não"],
                selected: dialog.selected,
                destructive: None,
            },
            Modal::Conflict { document } => DialogView {
                title: "Arquivo alterado fora do editor".into(),
                message: format!(
                    "{} mudou no disco e não foi gravado. Recarregar traz a versão do disco; manter a sua deixa gravar por cima.",
                    self.name(*document)
                ),
                input: None,
                error: None,
                buttons: vec!["Recarregar", "Manter a minha versão", "Cancelar"],
                selected: dialog.selected,
                destructive: Some(0),
            },
            Modal::ProjectReplace { lines, files } => DialogView {
                title: "Substituir no projeto".into(),
                message: format!(
                    "Trocar os resultados de {lines} {} em {files} {} por \"{}\"? Arquivos fechados são gravados agora; os abertos recebem a troca no texto, com desfazer.",
                    if *lines == 1 { "linha" } else { "linhas" },
                    if *files == 1 { "arquivo" } else { "arquivos" },
                    super::text::sanitize(
                        self.project_search.replace.as_deref().unwrap_or_default()
                    )
                ),
                input: None,
                error: None,
                buttons: vec!["Substituir", "Cancelar"],
                selected: dialog.selected,
                destructive: Some(0),
            },
        };
        Some(view)
    }

    /// Tecla segurada que o diálogo aceita: só apagar no campo do "Salvar
    /// como" (a digitação segurada chega como `Event::Text`).
    pub(super) fn dialog_repeats(&self, chord: Chord) -> bool {
        matches!(
            self.dialog,
            Some(DialogState {
                kind: Modal::SaveAs { .. } | Modal::Rename { .. },
                ..
            })
        ) && chord.key == Key::Backspace
    }

    /// Tecla com um diálogo aberto. Tecla segurada só chega aqui para digitar
    /// e apagar no campo (ver [`Self::dialog_repeats`]): nunca aciona botões.
    pub(super) fn dialog_key(&mut self, chord: Chord) {
        self.message = None;
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        // A confirmação pode ter sumido do estado (documento fechado por
        // outro caminho): o diálogo some junto.
        if matches!(dialog.kind, Modal::Confirm { .. })
            && self.app.state.pending_confirmation().is_none()
        {
            self.dialog = None;
            return;
        }
        let count = match &dialog.kind {
            Modal::Conflict { .. } => 3,
            _ => 2,
        };
        if let Modal::Confirm { token, trigger } = &dialog.kind
            && keys::classic(chord).as_ref() == Some(trigger)
        {
            let token = *token;
            self.dialog = None;
            self.confirm_discard(token);
            return;
        }
        match chord.key {
            Key::Escape => {
                self.swallow_repeat = true;
                self.cancel_dialog();
            }
            Key::Tab if chord.modifiers.shift => {
                dialog.selected = (dialog.selected + count - 1) % count
            }
            Key::Tab | Key::Right => dialog.selected = (dialog.selected + 1) % count,
            Key::Left => dialog.selected = (dialog.selected + count - 1) % count,
            Key::Enter => {
                self.swallow_repeat = true;
                let selected = dialog.selected;
                self.press(selected);
            }
            Key::Backspace => {
                if let Modal::SaveAs { input, error, .. } | Modal::Rename { input, error, .. } =
                    &mut dialog.kind
                {
                    input.pop();
                    *error = None;
                }
            }
            // Texto digitado chega depois, como `Event::Text`.
            _ => {}
        }
    }

    /// Texto digitado com um diálogo aberto: só o campo do caminho recebe.
    pub(super) fn dialog_text(&mut self, text: &str) {
        if let Some(DialogState {
            kind: Modal::SaveAs { input, error, .. } | Modal::Rename { input, error, .. },
            ..
        }) = self.dialog.as_mut()
        {
            input.extend(text.chars().filter(|ch| !ch.is_control()));
            *error = None;
        }
    }

    /// Esc: cancela o pedido. Recusar a substituição volta ao caminho.
    fn cancel_dialog(&mut self) {
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        match dialog.kind {
            Modal::Confirm { token, .. } => {
                let _ = self.app.state.confirm(token, Decision::Cancel);
            }
            Modal::Replace {
                document, input, ..
            } => self.open_save_as(document, input),
            Modal::StartServer(request) => self.lsp.deny(request.id),
            Modal::SaveAs { .. }
            | Modal::Conflict { .. }
            | Modal::ProjectReplace { .. }
            | Modal::Rename { .. } => {}
        }
    }

    /// Aciona o botão `index` do diálogo aberto.
    pub(super) fn press(&mut self, index: usize) {
        let Some(dialog) = self.dialog.as_ref() else {
            return;
        };
        match (&dialog.kind, index) {
            (Modal::Confirm { token, .. }, 0) => {
                let token = *token;
                self.dialog = None;
                self.confirm_discard(token);
            }
            (Modal::SaveAs { .. }, 0) => self.confirm_save_as(),
            (Modal::Rename { .. }, 0) => self.confirm_rename(),
            (
                Modal::Replace {
                    document, input, ..
                },
                0,
            ) => {
                let (document, input) = (*document, input.clone());
                // O destino pode ter virado um link enquanto o diálogo estava
                // aberto: a política de acesso é conferida de novo.
                match self.save_target(&input) {
                    Ok(path) => {
                        self.dialog = None;
                        let result = self.texts.save_as(
                            &mut self.app.state,
                            &mut self.store,
                            document,
                            path,
                        );
                        self.report_save(document, result);
                    }
                    Err(error) => {
                        self.open_save_as(document, input);
                        self.save_as_error(error);
                    }
                }
            }
            (Modal::ProjectReplace { .. }, 0) => {
                self.dialog = None;
                self.replace_in_project();
            }
            (Modal::StartServer(request), index) => {
                let id = request.id;
                self.dialog = None;
                if index == 0 {
                    if let Some(failure) = self.lsp.grant(id) {
                        self.interface.notify(rte_core::ui::Level::Warning, failure);
                    }
                } else {
                    self.lsp.deny(id);
                }
            }
            (Modal::Conflict { document }, 0 | 1) => {
                let document = *document;
                self.dialog = None;
                if self.app.state.activate(document).is_ok() {
                    self.resolve_external(if index == 0 {
                        ExternalResolution::Reload
                    } else {
                        ExternalResolution::KeepMine
                    });
                }
            }
            _ => self.cancel_dialog(),
        }
    }

    /// "Salvar" no diálogo do caminho: confere a política de acesso, pede
    /// confirmação para substituir um arquivo existente e grava.
    fn confirm_save_as(&mut self) {
        let Some(DialogState {
            kind: Modal::SaveAs {
                document, input, ..
            },
            ..
        }) = self.dialog.clone()
        else {
            return;
        };
        let path = match self.save_target(&input) {
            Ok(path) => path,
            Err(error) => return self.save_as_error(error),
        };
        if path.exists() {
            self.dialog = Some(DialogState {
                kind: Modal::Replace {
                    document,
                    input,
                    path,
                },
                selected: 1,
            });
            return;
        }
        self.dialog = None;
        let result = self
            .texts
            .save_as(&mut self.app.state, &mut self.store, document, path);
        self.report_save(document, result);
    }

    /// Caminho absoluto do destino digitado, se a política de acesso deixa
    /// gravar nele.
    fn save_target(&self, input: &str) -> Result<PathBuf, &'static str> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return Err("Digite um caminho.");
        }
        let mut path = PathBuf::from(trimmed);
        if path.is_relative() {
            let base = self
                .root
                .clone()
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_default();
            path = base.join(path);
        }
        let resolved = crate::platform::access::resolved_target(&path)
            .map_err(|_| "A pasta de destino não existe.")?;
        match self.access.check_save(&path, &resolved) {
            AccessDecision::Allow => Ok(path),
            _ => Err(
                "Esse caminho não pode ser gravado (link para fora do projeto ou caminho inválido).",
            ),
        }
    }

    fn save_as_error(&mut self, text: &str) {
        if let Some(DialogState {
            kind: Modal::SaveAs { error, .. },
            ..
        }) = self.dialog.as_mut()
        {
            *error = Some(text.to_owned());
        }
    }
}
