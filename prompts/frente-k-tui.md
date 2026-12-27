# Frente K, parte 1 — visualizador no terminal

Objetivo: primeira tela do `rte` no terminal, somente leitura, sobre as libs
rats (`rats-runtime` d91f062, `rats-terminal`, `rats-input` v0.1.1,
`rats-theme` 0.1.1, `rats-widgets` a2b58dc).

Escopo entregue:

- `rats_editor::tui` com `Viewer`, mapa de teclas `classic`, desenho e cortes de
  linha;
- abas, explorador, numeração, avisos e status conforme as regiões do modo;
- confirmação de alterações não salvas na linha de avisos;
- sessão e recentes gravados ao sair;
- `rte_core::app::Application::start_with`.

Fora desta parte: edição, realce de sintaxe, paleta, diálogos desenhados, mouse
além da rolagem, área de transferência.

## Roteiro manual

1. `cargo run -- --dev .` na raiz do repositório.
2. Conferir o explorador à direita e a tela de boas-vindas.
3. Ctrl+E, setas até `Cargo.toml`, Enter: o arquivo abre numa aba.
4. Ctrl+End e Ctrl+Home: o texto rola até o fim e volta.
5. Ctrl+B oculta o explorador; Ctrl+B mostra de novo.
6. Alt+F1 troca para o modo minimalista (só o texto).
7. Ctrl+Q sai e restaura o terminal. Rodar `cargo run -- --dev .` de novo
   reabre o `Cargo.toml`.
