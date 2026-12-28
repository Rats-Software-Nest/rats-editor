# Frente L, parte 1: busca no arquivo (L.1)

Plano: "rats-editor — próxima etapa" (Claude Doc), opção C, atividade L.1.

Objetivo: barra de busca na parte de baixo do texto (Ctrl+F), destaque das
ocorrências, F3 e Shift+F3, contagem "3 de 12", opções de maiúsculas e palavra
inteira, Esc fecha e mantém a seleção. Busca incremental com prazo por desenho,
como o realce.

Escopo entregue:

- `src/tui/find.rs`: `FindBar` (consulta, opções, ponto de partida por
  documento, contagem em cache por revisão), `LastSearch` para F3 com a barra
  fechada, contagem com prazo (10 ms por desenho, 100 ms por tique) e limite de
  100 000 resultados;
- teclas Ctrl+F, F3 e Shift+F3 no perfil classic; Alt+C e Alt+W na barra;
- texto digitado e colado vai para a consulta; edições do documento ficam
  bloqueadas com a barra aberta;
- destaque das ocorrências visíveis (fundo `overlay` e sublinhado).

Fora desta parte: substituir e expressões regulares (L.2), busca no projeto
(L.3) e substituição no projeto (L.4).

## Roteiro manual

1. `cargo run -- --minimal README.md`, Ctrl+F e digitar uma palavra: a
   seleção acompanha cada letra e a barra mostra "1 de N".
2. Enter, F3 e Shift+F3 andam pelos resultados e dão a volta.
3. Alt+C e Alt+W mudam a contagem.
4. Esc fecha mantendo a seleção; F3 repete a busca.
