#!/usr/bin/env bash
# Abre o rte --gui numa tela virtual, com a GPU emulada pela CPU, digita com o
# Caps Lock, salva, sai e confere o arquivo gravado (Frente M).
#
# Precisa de xvfb, xdotool, mesa-vulkan-drivers, libxkbcommon-x11-0 e de uma
# fonte monoespaçada (fonts-dejavu-core).
set -euo pipefail

binary=$(realpath "${1:?uso: open-window.sh EXECUTÁVEL}")
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/projeto/.git"
printf 'gato\n' >"$work/projeto/notas.txt"

cat >"$work/conduzir.sh" <<'SCRIPT'
#!/usr/bin/env bash
set -euo pipefail
binary=$1 work=$2
trap 'status=$?; echo "falhou (saída $status) na linha $LINENO"; cat "$work/erros" 2>/dev/null' ERR
"$binary" --gui --minimal "$work/projeto/notas.txt" 2>"$work/erros" &
pid=$!
window=
for _ in $(seq 60); do
  window=$(xdotool search --name 'rte$' 2>/dev/null | head -1 || true)
  [[ -n "$window" ]] && break
  sleep 0.5
done
[[ -n "$window" ]] || { echo "a janela não abriu"; cat "$work/erros"; exit 1; }
echo "janela $window aberta"
# A janela nasce com "rte" e recebe o título do documento logo depois.
title=
for _ in $(seq 20); do
  title=$(xdotool getwindowname "$window")
  [[ "$title" == "notas.txt — projeto — rte" ]] && break
  sleep 0.5
done
echo "título: $title"
[[ "$title" == "notas.txt — projeto — rte" ]] || { echo "título inesperado"; exit 1; }
# Sem gerenciador de janelas, o foco é dado à mão.
xdotool windowfocus "$window" || true
sleep 2
xdotool key --delay 120 End Caps_Lock a b Caps_Lock c ctrl+s
sleep 1
xdotool key ctrl+q
for _ in $(seq 20); do kill -0 "$pid" 2>/dev/null || break; sleep 0.5; done
if kill -0 "$pid" 2>/dev/null; then kill "$pid"; echo "o rte não fechou"; cat "$work/erros"; exit 1; fi
wait "$pid"
SCRIPT
chmod +x "$work/conduzir.sh"

env -u WAYLAND_DISPLAY WGPU_BACKEND=vulkan XDG_STATE_HOME="$work/estado" XDG_CONFIG_HOME="$work/config" \
  timeout 90 xvfb-run --auto-servernum --server-args='-screen 0 1280x800x24' \
  "$work/conduzir.sh" "$binary" "$work"

content=$(cat "$work/projeto/notas.txt")
[[ -s "$work/erros" ]] && { echo "Mensagens do rte:"; cat "$work/erros"; }
echo "Arquivo gravado: $content"
[[ "$content" == "gatoABc" ]]
