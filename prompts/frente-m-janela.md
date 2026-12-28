# Frente M, parte 1: a mesma tela numa janela

Plano: "rats-editor — próxima etapa" (Claude Doc), opção A1, em 3 PRs:

1. **Este PR:** `rte --gui` abre o `Viewer` pelo `rats-wgpu`; fonte da
   configuração; altura da linha pelas preferências; teste em tela virtual.
2. Título da janela com o documento e o estado (modificado), fontes de
   reserva (emoji, ideogramas) e ícone/arquivo `.desktop`.
3. Ajustes que a janela pede: rolagem suave por pixels do mouse, cursor em
   barra no modo de inserção e o que aparecer no teste na máquina do Beck.

Escopo entregue:

- dependência `rats-wgpu` (rev `84e28c4`, a do `rats-term`; mesmo
  `rats-runtime` d91f062 no grafo);
- `src/gui.rs`: `available`, `line_height`, `font`, `run`;
- `main.rs`: `Presentation::Gui` abre a janela;
- `scripts/open-window.sh` e o passo no CI.

## Roteiro manual

1. `cargo run -- --gui --dev .`: a janela abre com o explorador e o texto.
2. Digitar com Caps Lock e um acento composto (´ + a): sai `á`.
3. Ctrl+C num trecho e colar em outro programa.
4. Redimensionar a janela: a grade acompanha.
