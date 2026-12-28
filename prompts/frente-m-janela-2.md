# Frente M, parte 2: título, fontes de reserva e atalho

Plano: "rats-editor — próxima etapa" (Claude Doc), opção A1, PR 2 de 3.

Escopo entregue:

- `Viewer::title` e `Viewer::on_title`: título `● nome — projeto — rte`,
  entregue só quando muda; `gui::run` liga ao `WindowTitle` do `rats-wgpu`;
- `src/gui/fallback.rs`: fontes de reserva por `fc-match --sort monospace`,
  com os mesmos filtros do `rats-term` (primeira fonte do arquivo, TrueType
  ou CFF, sem bitmap colorido, estilo normal), 12 fontes e 64 MiB no máximo;
- `data/rats-editor.desktop`, `data/icons/hicolor/scalable/apps/rats-editor.svg`
  e `scripts/install-desktop.sh`;
- `scripts/open-window.sh` confere o título.

Fora: `app_id` no Wayland (o `rats-wgpu` não expõe), emoji coloridos em
bitmap (limite do `ratatui-wgpu` 0.6).

## Roteiro manual

1. `scripts/install-desktop.sh` e abrir "rats-editor" pelo menu.
2. Editar um arquivo: o título ganha "● ".
3. Abrir um arquivo com `漢字 ★ →`: os caracteres aparecem.
