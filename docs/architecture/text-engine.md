# Motor de texto (Frente J)

O crate `rte-text` é o motor de texto simples do editor: buffer, grafemas,
posições, cursor, seleção, edição, histórico e busca. Ele não tem formatação rica
e não conhece nenhum tipo do editor. Depende só da `ropey` 1.6, da
`unicode-segmentation` e da `unicode-width` (as duas últimas são as mesmas do
rats-widgets). Quando o rats-writer chegar à Fase 1, o crate pode virar uma
biblioteca compartilhada só mudando de repositório (decisão 1 do plano de
integração).

## Peças

| Módulo | Papel |
| --- | --- |
| `storage` | Trait `TextStorage`; `RopeStorage` (padrão, `ropey`) e `StringStorage` (referência nos testes) |
| `buffer` | `Buffer`: texto com linhas em `\n`, fim de linha original, revisão e conversões de posição |
| `unicode` | Fronteiras de grafema sobre o armazenamento e largura de exibição com tabulação |
| `line_ending` | Detecção, normalização e reaplicação de `\n` e `\r\n` |
| `edit` | `Change` e `Transaction`, com inverso e mapeamento de posições |
| `selection` | `Selection` com âncora e cursor |
| `history` | Desfazer e refazer com agrupamento e marca de texto salvo |
| `search` | Busca literal, com ou sem caixa e por palavra inteira |
| `editor` | `TextEditor`: junta tudo e oferece os comandos de edição |

## Regras

- **Posições** são bytes UTF-8. A coluna de `Position` conta grafemas; a coluna de
  tela (`visual_column`) expande tabulações e conta caracteres largos como duas
  colunas.
- **O cursor nunca cai no meio de um grafema.** Seleções vindas de fora são
  ajustadas para trás até a fronteira mais próxima. Backspace e Delete apagam um
  grafema inteiro (`é` decomposto, emoji com tom de pele, bandeiras).
- **Subir e descer** lembram a coluna de tela de onde o movimento começou, até o
  próximo movimento horizontal ou edição.
- **Início da linha** alterna entre o primeiro caractere que não é espaço e a coluna
  zero.
- **Fim de linha:** o mais frequente no arquivo (`\n`, `\r\n` ou `\r` sozinho)
  vira o do buffer; sem linhas, vale `text.line-ending`. Internamente todas as
  quebras, inclusive o `\r` sozinho, viram `\n`, e o mesmo vale para texto colado
  e para a busca. Ao salvar, o fim de linha do buffer é reaplicado. Um arquivo que
  misturava tipos é salvo com um só, e `had_mixed_line_endings` avisa isso. Tratar
  o `\r` sozinho como quebra evita que ele grude num `\n` e vire um `\r\n` novo
  no arquivo salvo.
- **Histórico:** digitação contínua e Backspaces seguidos formam uma entrada só.
  O grupo fecha quando o cursor se move, ao trocar de tipo de edição, numa nova
  linha e ao salvar. Desfazer restaura a seleção de antes da edição.
- **Modificado:** `is_modified` compara a posição no histórico com a do último
  `mark_saved`, então desfazer até o ponto salvo volta a "não modificado".
- **Busca:** resultados só começam e terminam em fronteiras de grafema. Sem
  diferenciar caixa, a comparação usa a minúscula Unicode de cada caractere.
  Expressões regulares ficam para uma etapa seguinte.
- **Ajustes ao salvar** (`trim_trailing_whitespace`, `insert_final_newline`) entram
  no histórico como uma única edição, desfeita num passo só.

## Ligação com o restante do editor

- As opções de edição (`EditOptions`) e de salvamento (`SaveOptions`) espelham as
  chaves `text.tab-width`, `text.indentation`, `text.auto-indent`,
  `text.trim-trailing-whitespace` e `text.insert-final-newline` da Frente F.
- `Transaction::inverse` é a peça que liga o motor ao contrato da Frente D, em que
  cada comando reversível guarda o comando que o desfaz.
- Os documentos ganham texto na J.10, descrita abaixo.

## Texto dos documentos (J.10)

O estado de `rte-core` não guarda texto, e `rte-text` não conhece documentos. A
ligação fica em `rats_editor::documents::Texts`, que guarda um `TextEditor` por
documento pronto e mantém em acordo a revisão do estado e o histórico do motor:

- Bytes carregados passam pela decodificação da Frente I. A BOM volta ao salvar,
  e um arquivo sem fim de linha definido usa `text.line-ending`.
- `Texts::edit` aplica uma operação ao editor. Se o texto mudou, registra uma
  edição no estado; movimentos de cursor não registram nada.
- Desfazer ou refazer até o texto salvo marca o documento como salvo de novo.
- `save` e `save_as` aplicam os ajustes de salvamento como uma edição, gravam
  pelo estado (com detecção de conflito) e só então marcam o texto como salvo.
  Num conflito, o texto continua com as alterações.
- Manter a versão do editor depois de uma mudança externa faz o histórico
  esquecer o ponto salvo (`TextEditor::forget_saved`): desfazer até a versão
  carregada não o marca mais como salvo, porque o arquivo agora é outro.
- Documentos somente leitura aceitam movimentos e buscas, mas recusam operações
  que mudariam o texto e o salvamento no mesmo caminho. Um arquivo sem permissão
  de escrita pode ser salvo com outro nome; um aberto com substituições (bytes
  que não eram UTF-8) não pode, para não perder os bytes originais.
- Antes de tocar no texto, `Texts` confere que o estado aceitará registrar a
  edição (aplicação aberta, documento pronto, caminho definido ao salvar). Uma
  recusa não muda o texto nem a revisão.
- `retain_ready` descarta o texto de documentos fechados ou que voltaram a
  carregar para um recarregamento.

## Fora desta etapa

- Múltiplos cursores: o editor tem um cursor com seleção. As transações já mapeiam
  posições, o que permite acrescentar vários cursores sem mudar o histórico.
- Fechamento automático de pares (`text.auto-close-pairs`), quebra de linha
  automática e expressões regulares.

## Desempenho

Medido com `cargo run --release -p rte-text --example medir` em 26/12/2026, num
contêiner com 4 núcleos Intel Xeon de 2,1 GHz. O texto tem linhas de código com
acentos e emoji.

| Arquivo | Abrir | 1000 teclas no meio | 1000 linhas abaixo | Desfazer | Buscar sem caixa | Serializar |
| --- | --- | --- | --- | --- | --- | --- |
| 1 MB | 1,4 ms | 0,6 ms (0,6 µs por tecla) | 1,0 ms | 0,4 ms | 6 ms | 0,9 ms |
| 50 MB | 78 ms | 0,6 ms (0,6 µs por tecla) | 1,1 ms | 0,4 ms | 341 ms | 67 ms |

Digitar e mover não dependem do tamanho do arquivo. Buscar e serializar copiam o
texto inteiro: a 50 MB a busca leva cerca de um terço de segundo, e uma busca
incremental por pedaços fica para quando a interface de busca existir.
