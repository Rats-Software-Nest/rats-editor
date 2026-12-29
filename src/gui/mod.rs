//! Frontend de janela (Frente M, parte 1).
//!
//! O [`Viewer`] da TUI desenha num buffer do Ratatui; aqui o `rats-wgpu`
//! mostra esse buffer numa janela, com a mesma interface, os mesmos atalhos e
//! o mesmo estado. A janela entrega o texto digitado (`Event::Text`), com
//! Caps Lock, acentos compostos e IME, e cuida da área de transferência do
//! sistema quando o editor copia.
//!
//! A fonte vem da configuração (`appearance.font-family`), procurada entre as
//! instaladas; sem ela, a monoespaçada do sistema. A variável `RTE_FONT`
//! aponta um arquivo `.ttf`/`.otf` e tem precedência. A altura da linha sai de
//! `appearance.font-size`, `appearance.line-height` e `appearance.ui-scale`.
//! Caracteres que a fonte principal não tem vêm das fontes de reserva
//! ([`fallback`]). O título da janela acompanha o documento ativo.

pub mod fallback;

use crate::tui::Viewer;
use rats_runtime::Runtime;
use rats_wgpu::{Decorations, FontFamily, SystemFonts, WindowResources, WindowTitle};
use rats_widgets::ColorDepth;
use rte_core::config::AppearanceSettings;
use std::{
    env, fs, io,
    num::{NonZeroU32, NonZeroUsize},
    path::PathBuf,
    time::Duration,
};

/// Variável com o caminho de uma fonte que substitui a da configuração.
pub const FONT_VARIABLE: &str = "RTE_FONT";

/// Nomes com que as versões da fonte oficial do rats aparecem instaladas.
const OFFICIAL_NAMES: [&str; 3] = [
    "MonaspiceXe Nerd Font Mono",
    "MonaspiceXe NFM",
    "Monaspice Xe Nerd Font Mono",
];

/// Monoespaçadas comuns, tentadas depois da que o fontconfig indicar. A
/// busca genérica do `fontdb` pode cair numa fonte de símbolos sem métricas de
/// célula, então ela fica por último.
const COMMON_MONOSPACE: [&str; 5] = [
    "DejaVu Sans Mono",
    "Liberation Mono",
    "Noto Sans Mono",
    "Ubuntu Mono",
    "Cascadia Mono",
];

/// Família monoespaçada padrão segundo o fontconfig, se ele estiver instalado.
fn fontconfig_monospace() -> Option<String> {
    let output = std::process::Command::new("fc-match")
        .args(["--format", "%{family[0]}", "monospace"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let family = String::from_utf8(output.stdout).ok()?;
    let family = family.trim();
    (output.status.success() && !family.is_empty()).then(|| family.to_owned())
}

/// Há um servidor gráfico para abrir a janela.
pub fn available() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// Altura da linha em pixels lógicos: tamanho em pontos (96 ppp) vezes a
/// altura de linha e a escala da interface, entre 8 e 96.
pub fn line_height(appearance: &AppearanceSettings) -> NonZeroU32 {
    let pixels = f64::from(appearance.font_size) * 4.0 / 3.0 * f64::from(appearance.line_height)
        / 100.0
        * f64::from(appearance.ui_scale)
        / 100.0;
    let pixels = pixels.round().clamp(8.0, 96.0) as u32;
    NonZeroU32::new(pixels).expect("altura entre 8 e 96")
}

/// Lê a fonte da janela.
pub fn font(appearance: &AppearanceSettings) -> io::Result<FontFamily> {
    if let Some(path) = env::var_os(FONT_VARIABLE).filter(|value| !value.is_empty()) {
        let path = PathBuf::from(path);
        let regular = fs::read(&path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("não foi possível ler a fonte de {FONT_VARIABLE}: {error}"),
            )
        })?;
        return Ok(FontFamily {
            regular,
            bold: None,
            italic: None,
            bold_italic: None,
        });
    }
    let fonts = SystemFonts::load();
    let configured = appearance.font_family.as_str();
    let system = fontconfig_monospace();
    std::iter::once(configured)
        .chain(OFFICIAL_NAMES)
        .chain(system.as_deref())
        .chain(COMMON_MONOSPACE)
        .find_map(|name| fonts.family(name))
        .or_else(|| fonts.monospace(configured))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("nenhuma fonte monoespaçada instalada; aponte uma com {FONT_VARIABLE}"),
            )
        })
}

/// Abre a janela e conduz o editor até o usuário sair.
pub fn run(mut viewer: Viewer) -> io::Result<()> {
    let appearance = viewer.app.settings.appearance.clone();
    let family = font(&appearance)?;
    // A janela desenha qualquer cor.
    viewer.set_color_depth(ColorDepth::TrueColor);
    viewer.set_window(true);
    let title = WindowTitle::default();
    let sink = title.clone();
    viewer.on_title(move |text| sink.set(text));
    let fallbacks = fallback::load(&family.regular);
    let fallback_fonts: Vec<&[u8]> = fallbacks.iter().map(Vec::as_slice).collect();
    let capacity = NonZeroUsize::new(16).expect("capacidade positiva");
    let waker = viewer.lsp.waker();
    let (runtime, sender) = Runtime::new(viewer, Duration::from_millis(500), capacity);
    waker.set(sender);
    rats_wgpu::run_with_resources(
        runtime,
        rats_wgpu::Options {
            title: "rte",
            font: &family.regular,
            logical_font_height: line_height(&appearance),
            decorations: Decorations::Auto,
        },
        WindowResources {
            styles: family.styles(),
            fallback_fonts: &fallback_fonts,
            title: Some(title),
            ..WindowResources::default()
        },
    )
    .map_err(|error| io::Error::other(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_height_follows_the_settings() {
        let mut appearance = AppearanceSettings::default();
        // 13 pt = 17,3 px, vezes 140 %.
        assert_eq!(line_height(&appearance).get(), 24);
        appearance.ui_scale = 200;
        assert_eq!(line_height(&appearance).get(), 49);
        appearance.font_size = 72;
        appearance.line_height = 300;
        assert_eq!(line_height(&appearance).get(), 96);
        appearance.font_size = 6;
        appearance.line_height = 100;
        appearance.ui_scale = 50;
        assert_eq!(line_height(&appearance).get(), 8);
    }
}
