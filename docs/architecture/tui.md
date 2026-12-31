# Interface de terminal (Frente K)

A tela do `rte` no terminal fica em `rats_editor::tui`. A parte 1 trouxe o
visualizador (abrir, navegar, trocar de modo e de aba); a parte 2 trouxe a
edição: digitar, apagar, recuar, desfazer, refazer, salvar e resolver mudanças
externas; a parte 3 trouxe a paleta de comandos e a parte 4, o realce de
sintaxe. Diálogos desenhados e mouse completo vêm nas próximas partes.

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
| Enter | nova linha com o recuo da anterior; no explorador, abrir ou expandir |
| Backspace, Delete | apagar antes ou depois do cursor |
| Tab, Shift+Tab | recuar (sem seleção, insere um nível) e desfazer o recuo |
| Ctrl+Z, Ctrl+Y (ou Ctrl+Shift+Z) | desfazer e refazer |
| Ctrl+A | selecionar tudo |
| Ctrl+C, Ctrl+X, Ctrl+V | copiar, recortar e colar (registro do editor e OSC 52) |
| Ctrl+D | duplicar as linhas da seleção |
| Alt+↑, Alt+↓ | mover as linhas da seleção |
| Ctrl+S | salvar; sem nome, pergunta o caminho |
| Ctrl+N | novo documento sem nome |
| Ctrl+R | recarregar depois de uma mudança externa (confirma se há alterações) |
| Ctrl+K | manter a versão do editor depois de uma mudança externa |
| Ctrl+P | paleta: arquivos abertos, recentes e do projeto |
| F1 ou Ctrl+Shift+P | paleta de comandos |
| Ctrl+G | paleta: ir para linha (`:linha` ou `:linha:coluna`) |
| Ctrl+F | buscar no arquivo (barra de busca) |
| Ctrl+H | substituir no arquivo (barra com a linha de substituição) |
| Ctrl+Shift+F ou Alt+F | buscar no projeto (painel Busca) |
| Ctrl+H, Alt+X, Alt+A (no painel Busca) | substituir no projeto |
| F3, Shift+F3 | próximo e anterior resultado da última busca |
| F8, Shift+F8 | próximo e anterior diagnóstico do servidor de linguagem |
| Alt+K | documentação do símbolo sob o cursor (fecha na próxima tecla) |
| F12 | ir para a definição |
| Alt+B | voltar ao ponto de antes da definição |
| F2 | renomear o símbolo sob o cursor em todos os arquivos (sem gravar) |
| Ctrl+Espaço | sugestões para completar; na lista, ↑/↓ escolhem, Enter ou Tab aceitam e Esc fecha |
| Esc | cancelar a confirmação, dispensar o aviso e voltar ao texto |

Atalhos de comando só valem no toque: segurar a tecla repete só digitação,
apagar, Enter e movimentos.

## Digitação

O `rats-terminal` v0.2.0 entrega cada caractere digitado em dois eventos: a
tecla (`Event::Key`, letras ASCII em minúsculas, com o Shift à parte), usada só
para atalhos, e depois o texto (`Event::Text`, com a caixa original). O `rte`
insere texto só a partir do `Event::Text` (`Viewer::typed_text`), então Caps
Lock, acentos compostos e caracteres fora do ASCII entram como digitados, sem
duplicar. Combinações com Ctrl, Alt ou Super geram só a tecla; a exceção é o
AltGr no Windows, que chega como Ctrl+Alt e o host já converte em texto. O texto vai para
o campo do diálogo aberto, para a consulta da paleta ou para o documento; com o
explorador em foco, é ignorado.

## Mouse (K.10)

O desenho guarda a geometria clicável do último quadro (`mouse::Hits`):

- clicar no texto põe o cursor no grafema clicado (metade direita de um
  caractere largo ou de uma tabulação vai para depois dele; depois do fim da
  linha, o fim dela; na numeração, o começo da linha);
- arrastar seleciona desde onde o botão foi apertado, rolando uma linha ao
  passar da borda (nunca além do fim do texto); Shift+clique estende a
  seleção;
- clicar numa aba ativa o documento; numa linha do explorador, seleciona e
  abre o arquivo ou expande a pasta;
- com um diálogo aberto, só os botões dele respondem;
- clicar num resultado da paleta o escolhe; fora dela, a fecha;
- a roda rola o texto, como antes.

## Área de transferência (K.11)

Ctrl+C copia a seleção (sem seleção, só avisa) para um registro do editor e
pede ao host a cópia para o sistema (`View::take_clipboard_request`). O
`rats-terminal` a envia pela sequência OSC 52, que muitos terminais repassam à
área de transferência; uma recusa do terminal volta como `ClipboardError` e
vira aviso. Seleções acima de 74 000 bytes ficam só no registro, porque
terminais e multiplexadores costumam recusar sequências maiores. Ctrl+X copia e apaga; Ctrl+V cola o registro do editor. Colar do
sistema usa o colar do próprio terminal (em geral Ctrl+Shift+V), que chega como
`Paste` com o texto inteiro: no documento entra como um passo próprio de
desfazer (`TextEditor::paste`, que nunca se junta à digitação), com os fins de
linha normalizados; no campo do "Salvar como" e na paleta entra só a primeira
linha (cortada em `\r` ou `\n`), sem caracteres de controle. Ctrl+V usa o
mesmo caminho. Documentos somente leitura
recusam a colagem.

## Salvar

Ctrl+S grava pelo contrato da Frente I. Um documento sem nome abre o diálogo
"Salvar como": caminhos relativos partem da raiz do workspace (ou da pasta
atual), Enter grava e Esc cancela. O destino passa pela política de acesso
(`check_save`): links para fora do projeto são recusados como na abertura, e
o motivo aparece dentro do diálogo. Um arquivo existente abre o diálogo
"Substituir arquivo", com "Cancelar" escolhido; cancelar volta ao caminho
digitado. Segurar Enter ou Esc ao fechar um diálogo não chega ao documento.
Se o arquivo mudou fora do editor, nada é gravado e o diálogo oferece
"Recarregar" (pede confirmação se houver alterações), "Manter a minha versão"
(o próximo Ctrl+S grava por cima) ou "Cancelar". Ctrl+R e Ctrl+K continuam
fazendo o mesmo fora do diálogo. Documentos somente
leitura recusam edições com um aviso, mas o cursor e a seleção continuam
funcionando.

## Diálogos (K.07)

Confirmações destrutivas (fechar, fechar os outros, fechar todos, recarregar e
sair com alterações), "Salvar como", substituição de arquivo e conflito ao
salvar aparecem numa caixa com borda no meio da tela (`src/tui/dialog.rs`). O
texto das confirmações vem do `Dialog::confirmation` do `rte-core`, que cita
os documentos afetados.

Com um diálogo aberto, as teclas vão só para ele: Tab, Shift+Tab e ←/→
escolhem o botão, Enter aciona o escolhido e Esc cancela. Nas confirmações e
na substituição, o botão escolhido de início é sempre o que cancela, e o
botão que descarta aparece com a cor de aviso. Um novo toque no atalho que
pediu a confirmação (Ctrl+Q, Ctrl+W ou Ctrl+R) também descarta. Tecla
segurada nunca aciona botão nem confirma descarte. O diálogo encolhe em
terminais pequenos e some se a confirmação deixar de existir no estado.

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

## Paleta (K.06)

A paleta desenha a `Palette` da Frente G sobre o topo da tela. O prefixo da
consulta escolhe o que se busca, como no catálogo funcional: sem prefixo
arquivos, `>` comandos, `:` linha e `?` ajuda. `@`, `#` e `/` (símbolos e
conteúdo) mostram "ainda indisponível" até existirem as bibliotecas de
símbolos e busca.

A busca de arquivos inclui, além dos abertos e recentes, os arquivos do
workspace (`ProjectFiles` no `rte-core`), listados por
`platform::workspace::search_files` sem `target`, `node_modules` e pastas
ocultas. A listagem é refeita ao abrir a paleta se tiver mais de 30 s, e os
resultados de cada consulta ficam guardados até ela mudar. Setas movem a
seleção (dando a volta), PgUp/PgDn paginam até as pontas, Enter executa,
Backspace apaga e Esc fecha. Abrir a paleta não cancela uma confirmação
pendente: escolher de novo o comando que a pediu descarta.

Comandos que mexem no texto (novo documento, recarregar, manter a versão)
passam pelos mesmos caminhos dos atalhos. Comandos com argumentos obrigatórios
(trocar de modo por nome, mostrar uma região) avisam que a paleta ainda não
pede argumentos; os modos têm comandos próprios sem argumentos.

## Busca no arquivo (L.1)

Ctrl+F abre uma barra na última linha da área de texto. A seleção de uma linha
vira a consulta; sem ela, volta a última busca. A busca é incremental: cada
letra procura de novo a partir de onde a busca começou e, sem resultado, a
seleção volta ao ponto de partida.

| Tecla na barra | Ação |
| --- | --- |
| Enter, F3 | próximo resultado (dá a volta no fim) |
| Shift+Enter, Shift+F3 | resultado anterior (dá a volta no início) |
| Alt+C | diferenciar maiúsculas e minúsculas (`Aa`) |
| Alt+W | palavra inteira (`Palavra`) |
| Alt+R | expressão regular (`.*`) |
| Tab | alternar entre consulta e substituição (com Ctrl+H) |
| Enter no campo de substituição | substituir o resultado selecionado e ir ao próximo |
| Alt+A | substituir todos, num passo de desfazer |
| Backspace | apagar da consulta |
| Ctrl+V ou colar do terminal | colar a primeira linha na consulta |
| Esc | fechar a barra mantendo a seleção |

Com a barra aberta, teclas que editariam o documento (Delete, Tab, Ctrl+X,
Ctrl+D, Alt+↑/↓) são ignoradas; movimentos, salvar, desfazer e a paleta
continuam valendo. Com a barra fechada, F3 e Shift+F3 repetem a última busca.

A barra mostra "3 de 12" quando a seleção é um resultado, "12 resultados"
quando não é, e "Nenhum resultado". A contagem percorre o texto inteiro com
prazo de 10 ms por desenho e 100 ms por tique, como o realce, em pedaços de
256 KiB (o prazo vale mesmo sem resultados), e aparece como "12+" até
terminar; ela para em 100 000 resultados. Limite conhecido: cada letra da busca
incremental e cada F3 copiam o texto no `rte-text` (cerca de 0,3 s num arquivo
de 50 MB). O destaque (fundo e
sublinhado) procura só nas linhas visíveis. A busca é literal e respeita
fronteiras de grafema, pelo motor `rte-text`.

### Substituir e expressões regulares (L.2)

Ctrl+H abre a mesma barra com a linha "Substituir:". Se já há consulta, a
digitação vai direto para a substituição; Tab troca de campo. Enter no campo
de substituição troca o resultado selecionado (se a seleção for um resultado)
e seleciona o próximo; cada troca é um passo de desfazer. Alt+A troca todos os
resultados num único passo de desfazer e avisa quantos foram. A substituição
é lembrada ao fechar e reabrir a barra.

Alt+R liga a expressão regular, pelo crate `regex` no `rte-text`
(`rte_text::Pattern`): tempo linear, sem referências para trás nem
lookaround, `^` e `$` por linha, e a opção de maiúsculas vale em Unicode. Na
substituição, `$1`, `${nome}` e `$$` (cifrão) vêm dos grupos. Resultados
vazios (`^`, `a*`) e os que cortam um grapheme são pulados. Uma expressão
inválida mostra o erro na barra no lugar da contagem, e Enter ou Alt+A só
avisam. Em documentos somente leitura a busca funciona e a substituição é
recusada com aviso.

Com a barra aberta, Ctrl+H abre a linha de substituição e Ctrl+F a fecha, sem
trocar a consulta. Ao abrir a barra com uma seleção e a expressão regular
ligada, a seleção entra escapada (`a.b` vira `a\.b`). Numa tela baixa demais
para a segunda linha, a digitação vai para a consulta.

Limites conhecidos: na expressão regular, a contagem busca até o próximo
resultado de uma vez (sem resultados, percorre o resto do arquivo num único
desenho); e um resultado recusado por palavra inteira ou por cortar um
grapheme faz a busca seguir do caractere seguinte, sem tentar outro resultado
na mesma posição (`ab|abc` com palavra inteira não acha `abc`).

Num terminal que manda Ctrl+H no Backspace (código 0x08), Backspace abre a
substituição; a maioria manda 0x7F.

## Busca no projeto (L.3)

Ctrl+Shift+F mostra o painel Busca na região lateral (no lugar do explorador)
e põe o foco no campo da consulta. A maioria dos terminais manda Ctrl+Shift+F
igual a Ctrl+F; nesses, use Alt+F. Uma seleção de uma linha vira a consulta
(escapada, com a expressão regular ligada). O painel precisa de workspace e
da mesma largura mínima do explorador; com 100 colunas ou mais, ele tem 44.

| Tecla no painel | Ação |
| --- | --- |
| Enter | buscar; com resultados da consulta atual, abrir a linha selecionada |
| ↑, ↓, PgUp, PgDn, Ctrl+Home, Ctrl+End | andar pela lista |
| Alt+C, Alt+W, Alt+R | maiúsculas, palavra inteira e expressão regular (busca de novo) |
| Backspace, digitar, colar | editar a consulta |
| Esc | cancelar a busca em andamento e voltar ao texto |

Clicar numa linha da lista também abre o arquivo. Abrir seleciona o primeiro
resultado da linha e passa o foco ao texto. Teclas que editariam o documento
não chegam a ele com o painel em foco; salvar, sair, trocar de documento e a
paleta continuam valendo.

A varredura (`platform::project_search`) roda numa thread com o crate
`ignore`: respeita `.gitignore`, `.ignore` e o exclude do Git (mesmo sem
repositório; ignores de pastas acima da raiz não valem), pula pastas ocultas, `.git`, `target` e `node_modules`, não
segue links simbólicos e ignora arquivos binários (byte nulo nos primeiros
8 KiB), maiores que 8 MiB ou que não são UTF-8. Limites: 50 000 arquivos
lidos e 5 000 linhas com resultado; o painel mostra "(limite)". Os resultados
chegam por arquivo, aos poucos, a cada tique (500 ms) e a cada tecla. A busca
usa o mesmo `rte_text::Pattern` da barra (L.2) e lê o disco: alterações não
salvas de documentos abertos não entram. Um resultado num arquivo que ainda
espera confirmação (arquivo grande) abre sem pular para a linha, com um aviso.

Fora desta parte: a paleta ainda não busca conteúdo.

## Substituir no projeto (L.4)

Com o painel Busca em foco, Ctrl+H mostra o campo "Substituir" (de novo,
esconde) e Tab troca de campo. Os cabeçalhos de arquivo ganham `[x]`; Alt+X
tira ou devolve o arquivo da linha selecionada. Alt+A, ou Enter no campo
"Substituir", abre um diálogo com as contagens, com "Cancelar" escolhido.
A expressão regular aceita `$1` e `${nome}` como na barra (L.2).

Só os resultados da busca atual valem: se a consulta ou as opções mudaram,
se a busca ainda roda, foi cancelada ou parou num limite, o painel pede para
buscar de novo.

- Arquivos fechados (`platform::project_replace`): lidos de novo pelo
  `FsStore`; se a marca (data e tamanho) mudou desde a busca, ficam de fora.
  Senão, todos os resultados são trocados e o arquivo é gravado de forma
  atômica com a mesma checagem de conflito do salvar, mantendo a BOM e o fim
  de linha (a troca vê só `\n`, como no editor; um arquivo com fins de linha
  misturados é trocado como está). Passa pela mesma política de acesso do
  salvar: links simbólicos para fora do projeto, em qualquer parte do
  caminho, e arquivos sem permissão de escrita ficam de fora.
- Documentos abertos (também os abertos por outro caminho até o mesmo
  arquivo): recebem a troca no texto, numa única entrada do
  histórico (um Ctrl+Z desfaz), e não são salvos. Somente leitura ou ainda
  carregando ficam de fora.

Depois, a linha de avisos resume o que foi trocado e o que ficou de fora, e a
busca roda de novo. A busca lê o disco, então documentos abertos e ainda não
salvos continuam aparecendo com o conteúdo antigo até serem salvos.

## Realce de sintaxe (K.05)

O realce fica em `rats_editor::highlight`, fora da TUI, para a GUI reaproveitar.
Ele usa as gramáticas padrão do `syntect` 5.3 (a mesma versão e os mesmos
recursos do `rats-widgets`, então não há cópia nova no grafo) e devolve papéis
do `[syntax]` do `rats-theme` (`keyword`, `string`, `number`, `comment`,
`function`, `macro`, `type`, `module`, `operator`, `parameter`) por trecho de
linha. A linguagem vem da extensão ou do nome do arquivo e, sem caminho, da
primeira linha (`#!/bin/bash`); ela aparece na barra de status.

O `syntect` analisa do início do arquivo, então o estado é guardado a cada 128
linhas e também na primeira linha da tela; os trechos da tela ficam guardados
enquanto o texto não muda, então mover o cursor não reanalisa nada. Depois de
uma edição, o buffer do `rte-text` informa o primeiro byte alterado
(`Buffer::first_change_since`, que lembra as últimas 256 alterações) e só os
pontos depois dele são descartados, sem reler o texto anterior. Sem essa
informação, a análise recomeça. Recarregar o arquivo também a esquece.

A análise custa algumas dezenas de microssegundos por linha (em release,
cerca de 2,2 s para percorrer 1 MB de Rust; a primeira tela leva 25 ms). Para a
tela não travar, cada desenho tem 15 ms de prazo e cada tique, 150 ms: ao
saltar para longe (Ctrl+End num arquivo grande), as linhas aparecem sem cor e
ganham realce quando a análise chega lá. Arquivos acima de 8 MiB ou com
linhas acima de 16 KiB não são realçados.

Gramáticas fora do pacote padrão do `syntect` (TOML, por exemplo) ficam sem
realce por enquanto.
