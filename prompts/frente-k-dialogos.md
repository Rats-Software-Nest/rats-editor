# Frente K, parte 5 — diálogos (K.07)

Objetivo: tirar da linha de avisos as confirmações e o "Salvar como" e
mostrá-los como diálogos desenhados, com botões e um padrão seguro.

Escopo entregue:

- `src/tui/dialog.rs`: `DialogState` com o diálogo aberto e o botão
  escolhido; tipos `Confirm`, `SaveAs`, `Replace` e `Conflict`;
- confirmações com o texto do `Dialog::confirmation` do `rte-core`;
- teclas: Tab, Shift+Tab e ←/→ escolhem, Enter aciona, Esc cancela; um novo
  toque no atalho que pediu a confirmação descarta; tecla segurada não aciona;
- "Cancelar" escolhido de início nas confirmações, na substituição e no
  conflito; cancelar a substituição volta ao caminho digitado;
- erros do "Salvar como" (pasta inexistente, link para fora do projeto)
  dentro do diálogo;
- desenho centralizado com borda, quebra de linha por palavra, campo com o
  fim do texto visível e botões alinhados à direita.

Fora desta parte: clique do mouse nos botões (K.10), diálogos informativos
da fila do `rte-core` (ainda sem produtor na TUI), atalhos por letra.

## Roteiro manual

1. `cargo run -- --dev .`, digitar algo e Ctrl+W: o diálogo "Fechar
   documento" aparece com "Cancelar" destacado. Enter cancela.
2. Ctrl+W, Tab, Enter: fecha sem salvar.
3. Ctrl+N, digitar, Ctrl+S: diálogo "Salvar como". Digitar `README.md` e
   Enter: "Substituir arquivo" com "Cancelar"; Esc volta ao caminho.
4. Alterar o arquivo aberto em outro programa e Ctrl+S: diálogo de conflito
   com "Recarregar", "Manter a minha versão" e "Cancelar".
5. Ctrl+Q com alterações: "Sair sem salvar"; Ctrl+Q de novo sai.
