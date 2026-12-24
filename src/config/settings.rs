//! Seções de configuração do editor e seus valores padrão (F.1 a F.10).

use crate::{frontend::Presentation, keymap::Keymap, modes::LayoutOverride, modes::Mode};
use std::path::PathBuf;

/// Define um enum de escolha com identificadores estáveis.
macro_rules! choice {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[$vmeta:meta])* $variant:ident => $id:literal),+ $(,)? }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Todas as escolhas, na ordem de apresentação.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Identificador estável usado nos arquivos de configuração.
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$variant => $id),+
                }
            }

            pub fn from_id(id: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|value| value.id() == id)
            }
        }
    };
}

choice! {
    /// Densidade dos elementos de interface.
    Density { Compact => "compact", Comfortable => "comfortable", Spacious => "spacious" }
}

choice! {
    /// Animações de interface: discretas ou desligadas.
    Animations { Off => "off", Subtle => "subtle" }
}

choice! {
    /// Caractere usado na indentação.
    Indentation { Spaces => "spaces", Tabs => "tabs" }
}

choice! {
    /// Estilo da numeração de linhas. Mostrar ou ocultar a coluna é ajuste de
    /// região de cada modo (`modes.<modo>.line-numbers`).
    LineNumbers { Absolute => "absolute", Relative => "relative", Hybrid => "hybrid" }
}

choice! {
    /// Fim de linha usado em documentos novos.
    LineEnding { Lf => "lf", CrLf => "crlf" }
}

choice! {
    /// Quando salvar automaticamente.
    Autosave {
        Off => "off",
        /// Depois de `saving.autosave-delay-ms` sem digitação.
        AfterDelay => "after-delay",
        /// Quando a janela ou o editor perde o foco.
        OnFocusLoss => "on-focus-loss",
    }
}

choice! {
    /// Reação a um arquivo alterado por outro programa.
    ExternalChangePolicy {
        /// Sempre perguntar.
        Ask => "ask",
        /// Recarregar sem perguntar quando o documento não tem alterações.
        ReloadIfUnmodified => "reload-if-unmodified",
    }
}

choice! {
    /// Autorização para iniciar processos externos (tarefas, formatadores, LSP).
    /// Não existe "permitir sempre": a autorização é por operação.
    Permission { Deny => "deny", Ask => "ask" }
}

choice! {
    /// Nível mínimo dos registros de log.
    LogLevel {
        Error => "error",
        Warn => "warn",
        Info => "info",
        Debug => "debug",
        Trace => "trace",
    }
}

/// Temas oficiais do catálogo funcional. Temas próprios usam qualquer
/// identificador válido e são resolvidos pelo `rats-theme`.
pub const OFFICIAL_THEMES: [&str; 7] = [
    "rats-original",
    "dracula",
    "gruvbox",
    "everforest",
    "catppuccin",
    "nightfox",
    "material",
];

/// Todas as configurações do editor (F.1).
///
/// Os campos são públicos para leitura; valores montados à mão devem passar por
/// [`Settings::validate`](crate::config::Settings::validate). Alterações vindas de
/// usuário ou arquivos passam por [`Settings::set`](crate::config::Settings::set).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Settings {
    pub startup: StartupSettings,
    pub modes: ModeSettings,
    pub frontend: FrontendSettings,
    pub profile: ProfileSettings,
    pub appearance: AppearanceSettings,
    pub text: TextSettings,
    pub saving: SavingSettings,
    pub security: SecuritySettings,
    pub logging: LoggingSettings,
}

/// Inicialização (F.2): o que vale quando o CLI não escolhe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupSettings {
    pub mode: Mode,
    pub frontend: Presentation,
    /// Reabrir documentos e ajustes da última sessão.
    pub restore_session: bool,
    /// Mostrar a tela inicial quando nada é aberto.
    pub welcome_screen: bool,
}

impl Default for StartupSettings {
    fn default() -> Self {
        Self {
            mode: Mode::Minimal,
            frontend: Presentation::Tui,
            restore_session: true,
            welcome_screen: true,
        }
    }
}

/// Modos (F.3): visibilidade preferida das regiões de cada modo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeSettings {
    /// Guardar na sessão os ajustes feitos durante o uso. Desligado, cada
    /// sessão começa com as regiões de `layout`.
    pub remember_layout: bool,
    /// Diferenças em relação ao padrão de cada modo, uma por modo e região.
    pub layout: Vec<LayoutOverride>,
}

impl Default for ModeSettings {
    fn default() -> Self {
        Self {
            remember_layout: true,
            layout: Vec::new(),
        }
    }
}

/// Frontends (F.4): ajustes que só fazem sentido em TUI ou em GUI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrontendSettings {
    /// Bordas arredondadas com caracteres Unicode na TUI.
    pub tui_rounded_borders: bool,
    /// Captura de mouse na TUI.
    pub tui_mouse: bool,
    /// Raio dos cantos na GUI, em pixels lógicos (0 a 16).
    pub gui_corner_radius: u8,
}

impl Default for FrontendSettings {
    fn default() -> Self {
        // Bordas levemente arredondadas são preferência expressa no catálogo.
        Self {
            tui_rounded_borders: true,
            tui_mouse: true,
            gui_corner_radius: 6,
        }
    }
}

/// Perfil de edição (F.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSettings {
    pub keymap: Keymap,
    /// Perfil personalizado usado com `keymap = custom`; `None` usa o perfil
    /// personalizado padrão.
    pub custom_name: Option<String>,
    /// Tecla líder, por exemplo `space` ou `ctrl+space`.
    pub leader: String,
}

impl Default for ProfileSettings {
    fn default() -> Self {
        Self {
            keymap: Keymap::Classic,
            custom_name: None,
            leader: "space".to_owned(),
        }
    }
}

/// Aparência (F.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppearanceSettings {
    pub theme: String,
    pub font_family: String,
    /// Tamanho da fonte do editor, em pontos (6 a 72).
    pub font_size: u8,
    /// Altura de linha em porcentagem do tamanho da fonte (100 a 300).
    pub line_height: u16,
    pub ligatures: bool,
    pub density: Density,
    pub animations: Animations,
    pub high_contrast: bool,
    /// Escala da interface em porcentagem (50 a 300).
    pub ui_scale: u16,
}

impl Default for AppearanceSettings {
    fn default() -> Self {
        Self {
            theme: OFFICIAL_THEMES[0].to_owned(),
            font_family: "Monaspice Xe Nerd Font Mono".to_owned(),
            font_size: 13,
            line_height: 140,
            ligatures: true,
            density: Density::Comfortable,
            animations: Animations::Subtle,
            high_contrast: false,
            ui_scale: 100,
        }
    }
}

/// Comportamento textual (F.7). O motor que aplica estas regras é o `rats-text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextSettings {
    /// Largura da tabulação em colunas (1 a 16).
    pub tab_width: u8,
    pub indentation: Indentation,
    pub line_numbers: LineNumbers,
    pub word_wrap: bool,
    pub auto_indent: bool,
    pub auto_close_pairs: bool,
    pub trim_trailing_whitespace: bool,
    pub insert_final_newline: bool,
    pub line_ending: LineEnding,
    /// Colunas das réguas, em ordem crescente e sem repetição (até 8, 1 a 400).
    pub rulers: Vec<u16>,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self {
            tab_width: 4,
            indentation: Indentation::Spaces,
            line_numbers: LineNumbers::Absolute,
            word_wrap: false,
            auto_indent: true,
            auto_close_pairs: true,
            trim_trailing_whitespace: false,
            insert_final_newline: true,
            line_ending: LineEnding::Lf,
            rulers: Vec::new(),
        }
    }
}

/// Salvamento (F.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavingSettings {
    pub autosave: Autosave,
    /// Espera do salvamento automático, em milissegundos (250 a 600 000).
    pub autosave_delay_ms: u32,
    pub external_change: ExternalChangePolicy,
    /// Guardar cópias de recuperação de documentos não salvos.
    pub recovery_snapshots: bool,
    pub format_on_save: bool,
}

impl Default for SavingSettings {
    fn default() -> Self {
        Self {
            autosave: Autosave::Off,
            autosave_delay_ms: 1_000,
            external_change: ExternalChangePolicy::Ask,
            recovery_snapshots: true,
            format_on_save: false,
        }
    }
}

/// Segurança (F.9). Só a configuração do usuário altera esta seção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecuritySettings {
    pub external_processes: Permission,
    /// Seguir links simbólicos que saem da raiz do workspace.
    pub follow_external_symlinks: bool,
    /// Acima deste tamanho, em MiB, a abertura pede confirmação (1 a 4096).
    pub large_file_limit_mib: u32,
}

impl Default for SecuritySettings {
    fn default() -> Self {
        Self {
            external_processes: Permission::Ask,
            follow_external_symlinks: false,
            large_file_limit_mib: 64,
        }
    }
}

/// Logging (F.10). Só a configuração do usuário altera esta seção.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggingSettings {
    pub level: LogLevel,
    /// Diretório absoluto que substitui o destino XDG.
    pub directory: Option<PathBuf>,
    /// Dias de retenção (1 a 365).
    pub retention_days: u16,
    /// Tamanho máximo de cada arquivo, em MiB (1 a 1024).
    pub max_file_mib: u16,
    /// Registrar caminhos de arquivos; desligado por proteger dados sensíveis.
    pub record_paths: bool,
}

impl Default for LoggingSettings {
    fn default() -> Self {
        Self {
            level: LogLevel::Info,
            directory: None,
            retention_days: 14,
            max_file_mib: 10,
            record_paths: false,
        }
    }
}
