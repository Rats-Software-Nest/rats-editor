# Frente K, parte 2 — edição no terminal

Objetivo: editar texto na tela do `rte`, ligando as teclas ao motor `rte-text`
e ao salvamento da Frente I.

Escopo entregue:

- `keys::Edit` e `keys::typed` (maiúsculas refeitas a partir do Shift);
- digitar, apagar, Enter com recuo, Tab e Shift+Tab, desfazer, refazer,
  selecionar tudo, duplicar e mover linhas;
- Ctrl+S, "Salvar como" na linha de avisos, Ctrl+N;
- Ctrl+R e Ctrl+K para mudanças externas, com confirmação ao recarregar;
- confirmações generalizadas para a ação que as pediu.

Fora desta parte: paleta, realce, diálogos desenhados, área de transferência,
colagem, mouse além da rolagem.

## Roteiro manual

1. `cargo run -- --dev .` na raiz do repositório.
2. Ctrl+N, digitar `Olá, Mundo` e conferir as maiúsculas.
3. Ctrl+S, digitar `teste.txt`, Enter: o arquivo aparece na raiz.
4. Ctrl+Z desfaz, Ctrl+Y refaz; a aba mostra `●` quando há alterações.
5. Em outro terminal, `echo fora >> teste.txt`; voltar ao `rte`, Ctrl+S mostra
   o conflito; Ctrl+R recarrega (com alterações, pede um segundo Ctrl+R).
6. Ctrl+Q sai (pede confirmação se houver alterações).
