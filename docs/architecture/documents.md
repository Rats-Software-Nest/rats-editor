# Documentos (Frente E)

A Frente E completa o modelo de documentos do estado central: identidade e
caminhos, documentos sem nome, metadados, duplicatas, recentes, abas e ordenação,
pedidos de fechamento em lote, contrato de leitura e salvamento e mudanças feitas
por outros programas. O estado continua sem acessar disco: todo acesso passa por
uma implementação de `DocumentStore`.

## Identificação e caminhos

O `DocumentId` da Frente B continua sendo a identidade do documento na sessão.
Para reconhecer o mesmo arquivo aberto duas vezes, cada documento com caminho
guarda também uma chave normalizada (`path::normalize`): componentes `.` saem e
`..` é resolvido contra o componente anterior. A normalização é lexical; links
simbólicos não são seguidos e caminhos relativos não são completados com o
diretório atual, então quem abre deve passar caminhos absolutos. O caminho
original, inclusive com bytes não UTF-8, é preservado para exibição e gravação.

## Documentos sem nome

`open_untitled` numera os documentos sem nome (`Sem nome 1`, `Sem nome 2`…). O
número nunca é reutilizado na sessão. Um documento sem nome só ganha caminho por
`save_as`.

## Metadados

`DocumentState` expõe nome de exibição, chave normalizada, número de sem nome,
fixação, somente leitura, marca do arquivo (`FileStamp`), tamanho e mudança externa
pendente, além do carregamento e das revisões da Frente B.

## Duplicatas

`open_path` com um caminho já aberto ativa o documento existente e devolve seu
identificador, sem criar outro. `find_path` consulta sem abrir. `save_as` recusa um
caminho já aberto em outro documento (`StateError::AlreadyOpen`), e a restauração da
sessão ignora caminhos repetidos. O comando `document.open` devolve
`Outcome::Activated` quando o documento já estava aberto.

## Recentes e ordem de ativação

`recent()` lista os caminhos abertos na sessão, do mais novo ao mais antigo, sem
repetição e com no máximo `RECENT_LIMIT` (20) entradas. A lista fica só em memória;
persistir cabe ao `rats-config`. `recently_active()` lista os documentos abertos do
mais recentemente ativado ao menos, base para alternar entre os últimos documentos.
O documento que assume ao fechar o ativo vai para o topo dessa lista.

## Abas e ordenação

`tabs()` devolve a aba de cada documento: título, ativo, fixado, modificado,
somente leitura, carregamento e mudança externa. Arquivos de mesmo nome recebem os
diretórios mais próximos necessários para distingui-los (`mod.rs — app`,
`mod.rs — modes`), calculados sobre o caminho normalizado.

As abas fixadas ficam sempre antes das demais. `pin` leva o documento ao fim do grupo
fixado e `unpin` ao início do grupo não fixado. `move_document` reposiciona dentro do
grupo do documento. `sort_documents` ordena por nome, caminho ou ordem de abertura,
mantendo os grupos separados. As abas fixadas entram no snapshot da sessão.

## Abertura e fechamento

Além de fechar um documento e sair (Frente B), há `request_close_others` e
`request_close_all`. Os dois poupam abas fixadas e passam pela mesma confirmação
destrutiva, listando apenas os documentos que seriam fechados com alterações.
Comandos novos: `document.close-others`, `document.close-all`, `document.pin`,
`document.unpin`, `document.reload` e `document.keep-local`.

## Contrato de leitura e salvamento

`DocumentStore` tem três operações: `read` devolve bytes, marca e somente leitura;
`write` grava se a `Expectation` for atendida (`Unchanged(marca)`, `Absent` ou `Any`)
e devolve a nova marca; `stamp` consulta a marca atual. Falhas chegam como
`StoreError` sem caminho nem mensagem do sistema.

Fluxos no estado:

- `load` lê um documento em `Loading`, guarda marca e somente leitura e devolve os
  bytes para o motor de texto, ou deixa o documento em `Failed`.
- `save` grava a revisão informada exigindo que o arquivo esteja como na última
  leitura ou gravação. Somente leitura e sem nome são recusados antes de gravar.
- `save_as` grava num caminho novo, que passa a ser o do documento. A substituição de
  um arquivo existente deve ter sido confirmada pelo diálogo antes da chamada. Salvar
  como no próprio caminho é tratado como `save`, com detecção de conflito.
- Documentos lidos ou gravados pelo armazenamento ficam rastreados
  (`is_tracked`). Um documento carregado pela API antiga `finish_loading` não tem marca
  de base: `check_external` o ignora e o primeiro `save` grava sem comparar.
- Falha de gravação devolve `SaveOutcome::Failed` sem mudar o estado.

`MemoryStore` implementa o contrato em memória, com relógio lógico e métodos para
simular outro programa gravando, apagando ou negando acesso. Os testes da frente usam
apenas ele.

## Mudanças externas

`check_external` compara a marca de cada documento rastreado com o armazenamento e
registra `ExternalChange::Modified` ou `Deleted`, devolvendo só o que mudou desde a
última verificação. `save` também detecta a mudança e devolve
`SaveOutcome::Conflict` sem gravar.

`resolve_external` decide:

- `KeepMine` aceita o arquivo atual como base do próximo salvamento e marca o
  documento como modificado, pois o editor difere do disco. Se o arquivo foi apagado,
  o próximo salvamento o recria.
- `Reload` volta o documento a `Loading`. Com alterações não salvas, passa antes pela
  confirmação destrutiva (`DestructiveAction::Reload`). A confirmação fica obsoleta se
  a mudança externa deixar de existir antes da resposta. Um arquivo apagado não pode
  ser recarregado (`StateError::FileDeleted`), para não descartar o único conteúdo que
  resta.

## Limites desta frente

- Não há ainda adaptador de sistema de arquivos; ele chega com os frontends e o
  `rats-text`, que interpreta os bytes.
- Vigiar o disco continuamente (inotify) não faz parte da frente; `check_external` é
  chamado por quem decidir a política, como ao ganhar foco.
- Recentes e abas fixadas não são gravados em disco antes da integração com
  `rats-config`.
