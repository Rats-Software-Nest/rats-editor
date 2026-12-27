# Interface de terminal (Frente K, parte 1)

A primeira tela do `rte` no terminal fica em `rats_editor::tui`. Nesta parte ela é
um **visualizador**: abre, navega e mostra arquivos, troca de modo e de aba, mas
ainda não edita texto. Edição, paleta, realce de sintaxe e mouse completo vêm
nas próximas partes da Frente K.

## Bibliotecas

| Biblioteca | Uso |
| --- | --- |
| `rats-runtime` (rev `d91f062`) | laço de eventos, `View`, `Update` |
| `rats-terminal` | sessão do terminal (tela alternativa, modo bruto) |
| `rats-input` (v0.1.1) | teclas e modificadores normalizados |
| `rats-theme` (0.1.1) | papéis de cor da interface |
| `rats-widgets` (main `a2b58dc`) | abas, tema dos widgets e profundidade de cor |
| `ratatui` 0.30 | buffer de células e layout |

O `rats-runtime` fica na mesma revisão usada pelo `rats-terminal` e pelo
`rats-widgets`, para haver uma única versão dele no grafo.

## Estrutura

- `tui::Viewer` junta a `Application` do `rte-core`, os textos (`Texts`), o
  armazenamento em disco, a interface lógica (`Interface`), o registro de comandos
  e o autorizador de acesso.
- `tui::keys` traduz teclas em ações do perfil `classic`. Os outros perfis caem
  no `classic` até ganharem mapas próprios.
- `tui::render` desenha a tela a partir do estado: abas, explorador, texto com
  numeração, linha de avisos e barra de status. O que aparece segue as regiões
  visíveis do modo corrente.
- `tui::text` corta linhas em células: tabulações expandidas, largura dos
  grafemas, e caracteres de controle e marcas de direção de texto mostrados
  como `·` na cor de aviso.

## Atalhos (perfil classic)

| Atalho | Ação |
| --- | --- |
| Ctrl+Q | sair (confirma se há alterações) |
| Ctrl+W | fechar o documento (confirma se há alterações) |
| Ctrl+B | mostrar ou ocultar o painel lateral |
| Ctrl+E | alternar o foco entre o texto e o explorador |
| Ctrl+PgDn, Alt+→, Ctrl+Tab | próximo documento |
| Ctrl+PgUp, Alt+←, Ctrl+Shift+Tab | documento anterior |
| Alt+F1 … Alt+F8 | trocar de modo |
| setas, Home, End, PgUp, PgDn | mover o cursor |
| Ctrl+setas, Ctrl+Home, Ctrl+End | palavras e início ou fim do arquivo |
| Shift + movimento | estender a seleção |
| Enter (explorador) | abrir arquivo ou expandir pasta |
| Esc | cancelar a confirmação, dispensar o aviso e voltar ao texto |

Atalhos de comando só valem no toque: segurar a tecla não repete o comando.

## Confirmações

Enquanto não existem diálogos desenhados, um comando que precisa de confirmação
mostra o pedido na linha de avisos. Repetir o mesmo atalho descarta as
alterações; Esc ou qualquer outra tecla cancela.

## Avisos

A linha de avisos mostra a mensagem do último atalho ou a notificação mais
recente. Avisos que não são erro somem depois de 5 s; erros ficam até Esc.

## Sessão

Ao sair, a sessão é capturada antes de os documentos serem fechados e gravada
quando o laço termina, junto com os recentes. Ao focar o terminal e a cada
tique de 500 ms, o visualizador confere alterações externas (com o intervalo de
2 s da Frente I).

## Explorador

O explorador desenha as linhas do `Explorer` do `rte-core`. Cada pasta é lida
quando é expandida (`platform::workspace::list_children`), para abrir projetos
grandes sem varrer a árvore inteira e mostrar arquivos novos ao expandir de novo.
Num terminal estreito demais o explorador não aparece nem recebe o foco. Nomes
de arquivo, títulos de abas e avisos passam pela mesma troca de controles e
marcas de direção por `·` usada no texto.

## Testes

`src/tui/tests.rs` monta um projeto temporário e desenha a tela num
`TestBackend` do Ratatui, conferindo o texto de cada linha. O roteiro manual
está em `prompts/frente-k-tui.md`.
