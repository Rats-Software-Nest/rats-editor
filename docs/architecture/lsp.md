# Servidores de linguagem (Frente N)

O `rte` conversa com servidores de linguagem pelo LSP 3.17. A parte 1 traz
diagnósticos, a parte 2, hover e ir para a definição, a parte 3, completar
código, e a parte 4, renomear e os símbolos da paleta; a configuração por
servidor vem na parte seguinte.

## Quando um servidor é iniciado

Ao abrir um arquivo de uma linguagem conhecida, num projeto (há workspace) e
num modo com a ferramenta de diagnósticos (Desenvolvimento, Revisão,
Depuração, Assistido), o editor procura o programa no `PATH` e pergunta, num
diálogo, se pode iniciá-lo. "Agora não" vem escolhido. A autorização vale para
aquela execução (H.08: não existe "permitir sempre"); recusar, ou o servidor
cair, faz o editor não perguntar de novo por ele até reabrir.
Com `security.external-processes = "deny"`, nada é perguntado e um aviso
explica por quê. Programa ausente também gera um aviso, uma vez.

| Servidor | Programa | Extensões |
| --- | --- | --- |
| rust-analyzer | `rust-analyzer` | `rs` |
| pyright | `pyright-langserver --stdio` | `py`, `pyi` |
| typescript-language-server | `typescript-language-server --stdio` | `ts`, `tsx`, `js`, `jsx`, `mjs`, `cjs` |
| gopls | `gopls` | `go` |
| clangd | `clangd` | `c`, `h`, `cc`, `cpp`, `cxx`, `hpp` |

A tabela é fixa nesta parte; a configuração por linguagem vem depois.

## Processo e protocolo

- O servidor roda na raiz do projeto, com stdin e stdout ligados ao editor. A
  saída de erro é descartada, porque pode trazer caminhos e trechos do código.
- Leitura e escrita em threads próprias (`lsp::client`): a interface só
  enfileira e consome mensagens. Cada mensagem recebida acorda o laço pelo
  canal do `rats-runtime`.
- Mensagens como `serde_json::Value` (`lsp::protocol`), com limite de 64 MiB
  por mensagem. O crate `lsp-types` está parado desde 2024 e o editor usa
  poucas mensagens.
- Pedidos do servidor recebem resposta: `workspace/configuration` com `null`
  para cada item (o padrão do servidor), os outros com `null`.
- Ao sair, os servidores são encerrados em paralelo: `shutdown`, espera da
  resposta (até 1 s), `exit`, entrada fechada e, se o processo não sair em
  0,5 s, ele é morto. Um servidor que recusa `initialize` ou encerra é
  parado da mesma forma, sem segurar a interface, e não é pedido de novo.
- Só documentos dentro da raiz autorizada vão para o servidor: um arquivo
  aberto fora do projeto não é enviado.

## Sincronização

Documentos prontos com caminho são abertos no servidor (`didOpen`) com o
texto inteiro; cada nova revisão manda o texto inteiro de novo (`didChange`,
versão crescente); uma mudança no carimbo do arquivo (salvar, recarregar)
manda `didSave`, que dispara o `cargo check` do rust-analyzer; fechar manda
`didClose`. Mandar o texto inteiro é simples e sempre aceito pelo protocolo;
as mudanças incrementais ficam para quando o custo aparecer em arquivos
grandes.

## Posições e diagnósticos

O editor oferece `positionEncodings: ["utf-8", "utf-16"]`. Com UTF-8, a coluna
do servidor já é um deslocamento de bytes; com UTF-16 (o padrão do protocolo),
ela é convertida contando unidades de código na linha. Os diagnósticos guardam
a posição como o servidor mandou e são convertidos contra o texto atual ao
desenhar; uma coluna no meio de um caractere vai para o começo dele e um
trecho vazio vira o caractere da posição.

Na tela:

- erros e avisos sublinhados na cor da gravidade; informações só sublinhadas;
  dicas (que acompanham outro diagnóstico, como "esperado por causa disto")
  não aparecem;
- a barra de status mostra `✖ erros ⚠ avisos` do documento ativo;
- sem outro aviso, a barra de avisos mostra o diagnóstico sob o cursor
  (`rustc: mismatched types`);
- F8 e Shift+F8 selecionam o próximo e o anterior, dando a volta.

Quando um servidor encerra, os diagnósticos dele são apagados.

## Hover e definição (parte 2)

- **Alt+K** pede `textDocument/hover` na posição do cursor. A resposta
  (`MarkupContent`, `MarkedString` ou lista) vira texto sem as cercas de
  código do Markdown e aparece numa caixa abaixo do cursor (ou acima, sem
  espaço), com até 12 linhas. A próxima tecla fecha a caixa; Esc só fecha.
  Uma resposta que chega depois de o texto mudar, ou de outro documento
  ficar ativo, é descartada.
- **F12** pede `textDocument/definition`. Aceita `Location`, `LocationLink`
  e listas; abre o arquivo do primeiro destino (mesmo fora do projeto, como
  a biblioteca padrão) e seleciona o trecho. Com vários destinos, um aviso
  diz quantos.
- **Alt+B** volta ao ponto de antes do último salto (pilha de 50); se o
  documento foi fechado, reabre pelo caminho.
- Antes de cada pedido, o documento é sincronizado, para a posição valer no
  texto que o servidor vê. Sem servidor em execução, um aviso explica.

## Completar código (parte 3)

- **Ctrl+Espaço** pede `textDocument/completion`; os caracteres de gatilho
  que o servidor anuncia em `completionProvider.triggerCharacters` (só os de
  um caractere, como `.` e `:`) também pedem, em silêncio.
- O editor anuncia `snippetSupport: false`. Se um servidor ainda mandar um
  snippet, os marcadores saem (`${1:x}` vira `x`).
- A lista aparece sob o cursor (ou acima), com tipo, rótulo e detalhe, até
  10 linhas. Ela se filtra pela palavra antes do cursor: começo igual,
  começo sem caixa e letras em ordem, desempatando por `sortText`. Com
  `isIncomplete`, cada letra pede de novo.
- ↑/↓ e PageUp/PageDown escolhem; Enter ou Tab aceitam; Esc fecha. Mover o
  cursor para fora da palavra, colar ou clicar também fecha.
- Aceitar troca o `textEdit` (estendido até o cursor, com as letras digitadas
  desde o pedido) e aplica os `additionalTextEdits`, como um `use` no topo,
  num único Ctrl+Z (`TextEditor::replace_ranges`). Trocas extras sobrepostas
  ficam de fora.
- Uma resposta só vale se, desde o pedido, o documento continuou ativo e só
  letras de palavra foram digitadas logo depois do cursor.

## Renomear e símbolos (parte 4)

- **F2** abre um diálogo com a palavra sob o cursor. "Renomear" manda
  `textDocument/rename` com o novo nome. O `WorkspaceEdit` vale em `changes`
  ou `documentChanges`; criar, renomear ou apagar arquivos é recusado (o
  editor anuncia `resourceOperations: []`).
- As trocas são tudo ou nada quanto ao lugar: um arquivo fora do projeto
  recusa o renomear inteiro. Cada arquivo é aberto (se estava fechado) e
  recebe as trocas num só passo de desfazer, **sem gravar**; o documento de
  origem volta a ficar ativo, com o cursor no nome novo. A barra diz quantas
  trocas e arquivos.
- Uma resposta que chega depois de o documento mudar é descartada.
- Na paleta, **`@`** lista os símbolos do documento ativo
  (`textDocument/documentSymbol`, em árvore ou lista, com o contêiner) e
  **`#`** os do projeto (`workspace/symbol`, pedido de novo a cada mudança da
  consulta). O núcleo marca esses tipos como fornecidos pelo frontend
  (`PaletteKind::is_external`, `PaletteAction::Symbol`). Enter vai ao símbolo
  e entra na pilha de Alt+B. Sem servidor, a paleta diz por quê.

## Testes

`src/tui/tests_lsp.rs` usa um servidor simulado sobre `std::io::pipe`
(`lsp::Launcher`): pedido e recusa, modos sem diagnósticos, `deny`,
diagnósticos na tela e F8, sincronização de edição, salvamento e fechamento,
servidor que encerra, (`tests_navigation.rs`) hover, respostas vazias ou
antigas, definição em outro arquivo e volta, e (`tests_completion.rs`) lista,
filtro, gatilho, `textEdit` com troca extra e respostas vazias ou antigas, e
(`tests_symbols.rs`) renomear em documento aberto e arquivo fechado, recusas
e símbolos `@` e `#`. O rust-analyzer real foi conferido à mão num
terminal (`prompts/frente-n-lsp.md`).
