# Frente L, parte 2: substituir e expressões regulares (L.2)

Plano: "rats-editor — próxima etapa" (Claude Doc), opção C, atividade L.2.

Objetivo: Ctrl+H abre a barra com o campo de substituição. Substituir um e
substituir todos, em um passo de desfazer. Opção de expressão regular pelo
crate `regex`, com grupos (`$1`) e erro de sintaxe mostrado na barra.
Arquivos somente leitura só buscam.

Escopo entregue:

- `rte-text`: módulo `pattern` (`Pattern` literal ou regex, `find_between`,
  `find_all`, `find_next`, `find_previous`, `expand`) e, no editor,
  `find_pattern`, `replace_current` e `replace_all_pattern`;
- `src/tui/find.rs`: linha de substituição, Tab entre campos, Enter substitui,
  Alt+A todos, Alt+R regex, padrão compilado em cache, erro na barra, aviso
  em documentos somente leitura;
- barra com duas linhas no desenho e ajuda dos atalhos.

## Roteiro manual

1. `cargo run -- --minimal README.md`, Ctrl+H, digitar a consulta, Tab e a
   substituição; Enter troca um por vez e Ctrl+Z desfaz cada troca.
2. Alt+A troca todos e Ctrl+Z desfaz tudo de uma vez.
3. Alt+R e `(\w+)=(\d+)` com `$2=$1` troca os lados.
4. `(` mostra o erro da expressão na barra.
