#!/usr/bin/env bash
# Instala o atalho (.desktop) e o ícone do rats-editor para o usuário atual,
# em $XDG_DATA_HOME (padrão ~/.local/share). O executável `rte` precisa estar
# no PATH (por exemplo, com `cargo install --path .`).
set -euo pipefail

here=$(cd "$(dirname "$0")/.." && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
install -Dm644 "$here/data/rats-editor.desktop" "$data/applications/rats-editor.desktop"
install -Dm644 "$here/data/icons/hicolor/scalable/apps/rats-editor.svg" \
  "$data/icons/hicolor/scalable/apps/rats-editor.svg"
command -v update-desktop-database >/dev/null && update-desktop-database "$data/applications" || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$data/icons/hicolor" || true
echo "Instalado em $data"
