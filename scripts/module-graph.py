#!/usr/bin/env python3
"""Mapa de dependências entre os módulos de rte-core.

Lê `use crate::...` e caminhos `crate::modulo::` no código (ignora comentários
de documentação) e falha se houver ciclo entre os módulos de topo.
Uso: scripts/module-graph.py [--print]
"""

import pathlib
import re
import sys

SRC = pathlib.Path(__file__).resolve().parent.parent / "crates" / "rte-core" / "src"


def modules():
    names = set()
    for entry in SRC.iterdir():
        if entry.is_dir() and (entry / "mod.rs").exists():
            names.add(entry.name)
        elif entry.suffix == ".rs" and entry.stem not in ("lib", "main"):
            names.add(entry.stem)
    return names


def code(text):
    return "\n".join(
        line for line in text.splitlines() if not line.lstrip().startswith("//")
    )


def graph():
    names = modules()
    edges = {name: set() for name in names}
    for path in SRC.rglob("*.rs"):
        top = path.relative_to(SRC).parts[0].removesuffix(".rs")
        if top not in edges:
            continue
        text = code(path.read_text())
        found = set()
        # `use crate::{a::X, b::{Y, Z}};`: só o primeiro nível conta.
        for match in re.finditer(r"crate::\{(.*?)\};", text, re.S):
            depth, start, body = 0, 0, match.group(1) + ","
            for index, char in enumerate(body):
                if char == "{":
                    depth += 1
                elif char == "}":
                    depth -= 1
                elif char == "," and depth == 0:
                    found.add(body[start:index].strip().split("::")[0])
                    start = index + 1
        # `crate::a::X` em qualquer lugar do código.
        found.update(re.findall(r"crate::([a-z_]+)", text))
        edges[top].update(name for name in found if name in names and name != top)
    return edges


def cycles(edges):
    found, state, stack = [], {}, []

    def visit(node):
        state[node] = "open"
        stack.append(node)
        for target in sorted(edges[node]):
            if state.get(target) == "open":
                found.append(stack[stack.index(target):] + [target])
            elif target not in state:
                visit(target)
        stack.pop()
        state[node] = "done"

    for node in sorted(edges):
        if node not in state:
            visit(node)
    return found


def main():
    edges = graph()
    if "--print" in sys.argv:
        for node in sorted(edges):
            print(f"{node} -> {', '.join(sorted(edges[node])) or '(nada)'}")
    found = cycles(edges)
    for cycle in found:
        print("ciclo: " + " -> ".join(cycle), file=sys.stderr)
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
