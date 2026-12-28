# Frente K, parte 4 — realce de sintaxe (K.05)

Objetivo: colorir o código na tela do `rte` com as cores do `rats-theme`, sem
travar a interface em arquivos grandes.

Escopo entregue:

- `rats_editor::highlight::Highlighter`: gramáticas padrão do `syntect` 5.3
  (as mesmas do `rats-widgets`), papéis do `[syntax]` do tema por trecho,
  linguagem pela extensão, nome ou primeira linha;
- estado guardado a cada 128 linhas e na tela, invalidado a partir do
  primeiro byte alterado (`Buffer::first_change_since`);
- prazo de 15 ms por desenho e 150 ms por tique, com `pending`/`catch_up`;
- limites de 8 MiB por arquivo e 16 KiB por linha;
- linguagem na barra de status.

Fora desta parte: gramáticas extras (TOML), realce semântico via LSP, cores
de diagnóstico.

## Roteiro manual

1. `cargo run -- --dev crates/rte-core/src/app/state.rs`.
2. Palavras-chave, strings, comentários e números aparecem coloridos; a barra
   de status mostra "Rust".
3. Digitar `/*` no começo do arquivo: o resto vira comentário; Ctrl+Z volta.
4. Ctrl+End: as últimas linhas podem aparecer sem cor por um instante e
   ganham realce logo depois.
