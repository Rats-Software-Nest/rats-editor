#!/usr/bin/env bash
# Confere as fronteiras entre os crates do workspace (I.00):
# - rte-core não tem nenhuma dependência além da biblioteca padrão;
# - rte-text não depende de rte-core nem do rats-editor, para poder virar
#   biblioteca compartilhada só mudando de repositório;
# - os módulos de rte-core não formam ciclos.
set -euo pipefail
cd "$(dirname "$0")/.."

deps() {
    cargo tree --locked -p "$1" --target all --all-features --edges normal,build \
        --prefix none --format '{p}' \
        | awk 'NR > 1 { print $1 }' | sort -u
}

core=$(deps rte-core)
if [ -n "$core" ]; then
    echo "rte-core deve usar só a biblioteca padrão, mas depende de:" >&2
    echo "$core" >&2
    exit 1
fi

if deps rte-text | grep -qxE 'rte-core|rats-editor'; then
    echo "rte-text não pode depender de rte-core nem do rats-editor" >&2
    exit 1
fi

# O crate de texto compila sozinho, sem os outros crates do workspace.
cargo check --locked -p rte-text --all-targets

python3 scripts/module-graph.py
echo "fronteiras dos crates: ok"
