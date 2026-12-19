# Comandos (Frente D)

O módulo `commands` reúne as operações do editor num registro único. Paleta,
atalhos e menus futuros executam comandos pelo mesmo caminho, que valida
disponibilidade e argumentos antes de tocar no estado.

## Identificadores e metadados

Cada comando tem um `CommandId` estável no formato `categoria.ação`, como
`document.close` ou `mode.dev`. Os metadados (`CommandSpec`) seguem os campos do
registro universal aprovado para o `rats-actions`: ID, nome, descrição, categoria,
palavras-chave, argumentos, contexto (disponibilidade), confirmação e
reversibilidade. Ícones e atalhos ficam para `rats-assets` e `rats-input`.

Categorias: Aplicação, Documento, Navegação, Modo, Layout e Diálogo.

## Catálogo nativo

| ID | Argumentos | Confirma | Reversível |
| --- | --- | --- | --- |
| `document.new` | — | não | não |
| `document.open` | caminho | não | não |
| `document.close` | documento (opcional, ativo) | sim | não |
| `document.retry` | documento (opcional, ativo) | não | não |
| `navigation.next` | — | não | sim |
| `navigation.previous` | — | não | sim |
| `navigation.activate` | documento | não | sim |
| `mode.switch` | modo | não | sim |
| `mode.minimal` … `mode.assist` | — | não | sim |
| `layout.show-region` | região, modo (opcional, corrente) | não | sim |
| `layout.hide-region` | região, modo (opcional, corrente) | não | sim |
| `layout.toggle-region` | região, modo (opcional, corrente) | não | sim |
| `layout.reset` | — | não | não |
| `dialog.discard` | — | não | não |
| `dialog.cancel` | — | não | não |
| `app.quit` | — | sim | não |

Os oito atalhos de modo usam o identificador do registro de modos
(`mode.<id>`). A navegação percorre os documentos na ordem das abas e dá a volta
nas pontas. Sem argumento, `document.retry` usa o documento ativo se ele falhou e,
senão, o primeiro documento com falha.

## Argumentos

`ArgumentSpec` declara nome, tipo (`Path`, `Document`, `Mode`, `Region`),
obrigatoriedade e descrição. `Argument` carrega o valor já interpretado; converter o
texto digitado na paleta cabe ao futuro `rats-completion`. O registro recusa
argumento faltando, de tipo errado ou excedente.

## Disponibilidade

`CommandRegistry::availability` devolve o motivo (`Unavailable`) quando o comando não
pode rodar agora: aplicação encerrada, nenhum documento, apenas um documento para
navegar, nenhum documento com falha, nenhuma confirmação pendente ou modo já ativo.
`available()` lista o que pode ser executado, para a paleta.

## Execução

`CommandRegistry::execute` segue a ordem: comando conhecido, disponibilidade,
argumentos, execução no `EditorState`. Qualquer falha devolve `CommandError` sem
alterar o estado, com uma exceção herdada da Frente B: `dialog.discard` sobre uma
confirmação desatualizada devolve `StaleConfirmation` e descarta essa confirmação,
para que o usuário receba um pedido novo com a situação atual. O resultado (`Outcome`) informa documento aberto ou ativado, troca
de modo, confirmação pedida ou cancelamento. Fechar e sair passam pela confirmação
destrutiva da Frente B; `dialog.discard` e `dialog.cancel` respondem a ela.

## Contrato de histórico

Toda execução que muda o estado devolve um `HistoryEntry` com a invocação feita.
Comandos reversíveis trazem também a invocação inversa, e os testes verificam que
executá-la restaura o estado anterior. O inverso de um ajuste de região traz o modo
ajustado, então continua correto mesmo depois de uma troca de modo. Comandos que não mudam nada (trocar para o
modo corrente, ativar o documento já ativo, cancelar) não geram entrada. O undo e
redo do texto pertence ao `rats-text`; este histórico cobre apenas comandos sobre o
estado do editor. Guardar e percorrer o histórico fica com quem o consumir.

## Limites desta frente

- Comandos de extensões e ações personalizadas em TOML dependem do sistema de
  extensões e do `rats-actions`.
- Salvar e formatar dependem da leitura e gravação de arquivos (Frente E) e do
  `rats-text`.
