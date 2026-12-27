//! Montagem da aplicação a partir do disco: configuração, sessão, recentes e
//! documentos (I.07 a I.09).

use super::{
    access::file_facts,
    dirs::Directories,
    session_file::{load_recent, load_session, save_recent, save_session},
    settings_files::LoadedSettings,
    workspace::{find_root, workspace_root},
};
use rte_core::{
    app::{
        Application, DocumentId, EditorState, LoadOutcome, LoadState, SessionId, StateError,
        store::DocumentStore,
    },
    cli::LaunchOptions,
    config::LoggingPolicy,
    security::{AccessDecision, AccessPolicy},
};
use std::{
    io,
    path::{Path, PathBuf},
};

/// Raiz do workspace do caminho pedido no CLI. Sem caminho, não há workspace.
pub fn workspace_for(options: &LaunchOptions) -> Option<PathBuf> {
    options.path.as_deref().and_then(find_root)
}

/// Monta a aplicação com a configuração resolvida e, se
/// `startup.restore-session` estiver ligado, com a sessão e os recentes salvos.
///
/// O modo do CLI vence o da sessão, que vence o da configuração. Os ajustes de
/// regiões da sessão valem sobre os da configuração, a menos que
/// `modes.remember-layout` esteja desligado. Um arquivo indicado no CLI é
/// aberto por último e fica ativo.
pub fn build(
    options: LaunchOptions,
    loaded: &LoadedSettings,
    logging: LoggingPolicy,
    session: SessionId,
    dirs: Option<&Directories>,
) -> Result<Application, StateError> {
    let settings = loaded.resolution.settings.clone();
    let cli_mode = options.mode;
    let target = options
        .path
        .as_deref()
        .filter(|path| !path.is_dir())
        .map(|path| std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf()));
    let mut app = Application::configured(options, settings, logging, session);

    if let Some(dirs) = dirs {
        if app.settings.startup.restore_session {
            let mut snapshot = load_session(&dirs.session_file());
            if !app.settings.modes.remember_layout {
                snapshot.layouts.clear();
            }
            let layouts = snapshot.layouts.clone();
            let mode = cli_mode.or(snapshot.mode).or(Some(app.preferences.mode));
            let mut state = EditorState::restore(session, mode, snapshot);
            state.apply_layout(&app.settings.modes.layout);
            state.apply_layout(&layouts);
            app.state = state;
        }
        app.state.restore_recent(load_recent(&dirs.recent_file()));
    }
    if let Some(path) = target {
        app.state.open_path(path)?;
    }
    Ok(app)
}

/// O que aconteceu com um documento ao abrir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Opened {
    /// Carregado; os bytes seguem para o motor de texto.
    Loaded(DocumentId, Vec<u8>),
    Failed(DocumentId),
    /// A política de acesso pediu confirmação (arquivo grande) ou recusou;
    /// o documento continua em `Loading` até o frontend decidir.
    Held(DocumentId, AccessDecision),
}

/// Carrega os documentos em `Loading`, passando cada um pela política de
/// acesso antes de ler.
pub fn load_pending(
    state: &mut EditorState,
    store: &mut dyn DocumentStore,
    policy: &AccessPolicy,
) -> Result<Vec<Opened>, StateError> {
    let pending: Vec<(DocumentId, PathBuf)> = state
        .documents()
        .iter()
        .filter(|document| document.load_state() == LoadState::Loading)
        .filter_map(|document| Some((document.id(), document.path()?.to_path_buf())))
        .collect();
    let mut results = Vec::new();
    for (id, path) in pending {
        // Sem fatos (arquivo ausente), a leitura falha e registra o motivo.
        if let Ok(facts) = file_facts(&path) {
            let decision = policy.check_open(&path, &facts);
            if decision != AccessDecision::Allow {
                results.push(Opened::Held(id, decision));
                continue;
            }
        }
        results.push(match state.load(store, id)? {
            LoadOutcome::Loaded(content) => Opened::Loaded(id, content),
            LoadOutcome::Failed(_) => Opened::Failed(id),
        });
    }
    Ok(results)
}

/// Política de acesso para o workspace (ou nenhum).
pub fn access_policy(app: &Application, root: Option<&Path>) -> AccessPolicy {
    let root = root.and_then(|root| workspace_root(root).ok());
    AccessPolicy::new(&app.settings.security, root.as_ref())
}

/// Grava a sessão e os recentes para a próxima abertura.
pub fn persist(state: &EditorState, dirs: &Directories) -> io::Result<()> {
    save_session(&dirs.session_file(), &state.snapshot())?;
    save_recent(&dirs.recent_file(), state.recent())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{FsStore, settings_files::load_settings};
    use rte_core::modes::{LayoutOverride, Mode, Region};
    use std::fs;

    fn policy_for(dirs: &Directories) -> LoggingPolicy {
        LoggingPolicy {
            directory: dirs.state.join("logs"),
            ..LoggingPolicy::from_environment().unwrap()
        }
    }

    #[test]
    fn restores_session_and_opens_cli_file_last() {
        let home = tempfile::tempdir().unwrap();
        let dirs = Directories::under(home.path());
        let project = tempfile::tempdir().unwrap();
        let a = project.path().join("a.rs");
        let b = project.path().join("b.rs");
        fs::write(&a, "fn a() {}").unwrap();
        fs::write(&b, "fn b() {}").unwrap();

        // Primeira execução: abre a, muda para dev, grava a sessão.
        let options = LaunchOptions {
            path: Some(a.clone()),
            ..LaunchOptions::default()
        };
        let loaded = load_settings(&dirs, None, &options);
        let mut app = build(
            options,
            &loaded,
            policy_for(&dirs),
            SessionId::generate(),
            Some(&dirs),
        )
        .unwrap();
        app.state.start().unwrap();
        app.state.switch_mode(Mode::Development).unwrap();
        app.state
            .set_region_visible(Region::BottomPanel, false)
            .unwrap();
        persist(&app.state, &dirs).unwrap();

        // Segunda execução: restaura a e abre b pelo CLI.
        let options = LaunchOptions {
            path: Some(b.clone()),
            ..LaunchOptions::default()
        };
        let loaded = load_settings(&dirs, None, &options);
        let mut app = build(
            options,
            &loaded,
            policy_for(&dirs),
            SessionId::generate(),
            Some(&dirs),
        )
        .unwrap();
        assert_eq!(app.state.mode(), Mode::Development);
        let paths: Vec<_> = app
            .state
            .documents()
            .iter()
            .map(|d| d.path().unwrap().to_path_buf())
            .collect();
        assert_eq!(paths, vec![a.clone(), b.clone()]);
        assert_eq!(
            app.state.active_document().unwrap().path(),
            Some(b.as_path())
        );
        assert_eq!(app.state.recent()[..2], [b.clone(), a.clone()]);
        assert!(app.state.snapshot().layouts.contains(&LayoutOverride {
            mode: Mode::Development,
            region: Region::BottomPanel,
            visible: false
        }));

        let policy = access_policy(&app, None);
        let results = load_pending(&mut app.state, &mut FsStore::new(), &policy).unwrap();
        assert_eq!(results.len(), 2);
        assert!(matches!(&results[0], Opened::Loaded(_, _)));
        assert!(matches!(&results[1], Opened::Loaded(_, content) if content == b"fn b() {}"));
    }

    #[test]
    fn cli_mode_wins_and_restore_can_be_disabled() {
        let home = tempfile::tempdir().unwrap();
        let dirs = Directories::under(home.path());
        save_session(
            &dirs.session_file(),
            &rte_core::app::SessionSnapshot {
                mode: Some(Mode::Writing),
                documents: vec!["/nao/existe.md".into()],
                ..Default::default()
            },
        )
        .unwrap();

        let options = LaunchOptions {
            mode: Some(Mode::Focus),
            ..LaunchOptions::default()
        };
        let loaded = load_settings(&dirs, None, &options);
        let mut app = build(
            options,
            &loaded,
            policy_for(&dirs),
            SessionId::generate(),
            Some(&dirs),
        )
        .unwrap();
        assert_eq!(app.state.mode(), Mode::Focus);
        let policy = access_policy(&app, None);
        let results = load_pending(&mut app.state, &mut FsStore::new(), &policy).unwrap();
        assert!(matches!(results.as_slice(), [Opened::Failed(_)]));

        fs::create_dir_all(dirs.user_config.parent().unwrap()).unwrap();
        fs::write(&dirs.user_config, "[startup]\nrestore-session = false\n").unwrap();
        let options = LaunchOptions::default();
        let loaded = load_settings(&dirs, None, &options);
        let app = build(
            options,
            &loaded,
            policy_for(&dirs),
            SessionId::generate(),
            Some(&dirs),
        )
        .unwrap();
        assert!(app.state.documents().is_empty());
        assert_eq!(app.state.mode(), Mode::Minimal);
    }
}
