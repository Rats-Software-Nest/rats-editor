# Frente K, parte 3 — paleta de comandos (K.06)

Objetivo: desenhar no terminal a paleta lógica da Frente G e ligar seus
resultados às ações do editor.

Escopo entregue:

- `rte_core::ui::ProjectFiles` e `Palette::results_with`/`accept_with`, para
  a busca de arquivos incluir o workspace sem o núcleo ler o disco;
- Ctrl+P (arquivos), F1 ou Ctrl+Shift+P (comandos), Ctrl+G (linha);
- sobreposição no topo com consulta, tipo da busca e até 12 resultados;
- execução de comandos, abertura de arquivos, troca de documento e ida para
  linha e coluna.

Fora desta parte: argumentos de comandos na paleta, símbolos e conteúdo,
comandos de edição (salvar, desfazer) no registro de comandos.

## Roteiro manual

1. `cargo run -- --dev .` na raiz do repositório.
2. Ctrl+P, digitar `state`, Enter: abre `crates/rte-core/src/app/state.rs`.
3. F1, digitar `foco`, Enter: o modo muda para Foco.
4. Ctrl+G, digitar `120:5`, Enter: o cursor vai à linha 120, coluna 5.
5. Ctrl+P, digitar `?`: a ajuda lista os prefixos; Esc fecha.
