# Frente L, parte 3: busca no projeto (L.3)

Plano: "rats-editor — próxima etapa" (Claude Doc), opção C, atividade L.3.

Objetivo: Ctrl+Shift+F abre o painel de busca. Varredura em thread com
`ignore`, resultados aos poucos e cancelamento. Limite de arquivos e de
resultados, binários ignorados, links para fora do projeto recusados. Enter
ou clique abre o arquivo na linha.

Escopo entregue:

- `src/platform/project_search.rs`: `start` (thread + canal), `search`
  (síncrona, para testes), `SearchHandle` (cancela ao soltar), limites,
  `FileMatches`/`LineMatch`/`Summary`;
- `src/tui/search.rs`: estado do painel, teclas, abrir resultado, clique;
- painel Busca desenhado na região lateral (`draw_search`);
- Ctrl+Shift+F e Alt+F no perfil classic.

Diferenças em relação ao plano: a correspondência usa `rte_text::Pattern`
(a mesma da barra) em vez do `grep-searcher`, para manter as mesmas regras de
maiúsculas, palavra inteira e grafemas; links simbólicos não são seguidos em
vez de passarem pela política de acesso; a busca de conteúdo na paleta fica
para depois.

## Roteiro manual

1. `cargo run -- --dev .`, Alt+F, digitar `fn main` e Enter: os resultados
   aparecem agrupados por arquivo.
2. Setas e Enter abrem o arquivo com o resultado selecionado.
3. Alt+C, Alt+W e Alt+R buscam de novo; `(` mostra o erro.
4. Esc durante uma busca longa cancela.
