# Estado da aplicação (Frente B)

O módulo `app` concentra o estado central do editor, independente do frontend.
Ele valida cada transição e devolve `StateError` quando a mudança não é permitida,
sem alterar o estado. Nada aqui lê ou grava arquivos: quem faz E/S informa o
resultado ao estado.

## Identificação

`IDENTITY` reúne o nome do pacote (`rats-editor`), o executável (`rte`), a versão
do manifesto e o segmento de diretório usado em `rats/rats-editor/`. O CLI usa a
identificação em `--version` e a política de logs usa o segmento de diretório.

## Ciclo de vida

```text
Starting ──start()──▶ Running
   │                     │
   └─abort_startup()─┐   └─request_quit() / confirmação─┐
                     ▼                                  ▼
                   Closed ◀─────────────────────────────┘
```

`Application::start` inicializa o frontend e só então chama `start()`. Se o
frontend falhar, `abort_startup()` encerra o estado sem confirmação, pois nada
pôde ser editado. Em `Closed`, toda operação devolve `StateError::Closed`.

## Identificadores

`SessionId` distingue execuções em diagnósticos, a partir do relógio e do PID.
`DocumentId` cresce a cada abertura e nunca é reutilizado na sessão. Os dois são
temporários e não entram no snapshot.

## Documentos abertos e documento ativo

`open_untitled()` cria um documento sem nome, vazio e pronto. `open_path()`
registra um caminho em `Loading`, preservando o `PathBuf` nativo, inclusive
bytes não UTF-8. O documento aberto passa a ser o ativo. Ao fechar o ativo, o
vizinho seguinte assume; sem seguinte, o anterior; sem documentos, nenhum.

O conteúdo textual pertence ao `rats-text`. Caminhos duplicados, abas, ordenação
e metadados estão em [Documentos](documents.md).

## Carregamento, erro e recuperação

```text
Loading ──finish_loading(Ok)──▶ Ready
   │
   └──finish_loading(Err)──▶ Failed ──retry_loading()──▶ Loading
```

`LoadFailure` classifica o erro de E/S (`NotFound`, `PermissionDenied`,
`InvalidData`, `Other`) sem guardar caminho nem mensagem do sistema. Edições e
salvamentos exigem `Ready`.

## Alterações não salvas

Cada documento tem uma revisão atual e a revisão salva. `record_edit()` incrementa
a revisão. `mark_saved(id, revisão)` confirma o salvamento daquela revisão: edições
posteriores continuam não salvas, e uma confirmação atrasada não reabre alterações
já salvas. Uma revisão inexistente é recusada. `unsaved()` lista os documentos
modificados na ordem das abas.

## Fechamento, encerramento e confirmação destrutiva

`request_close(id)` e `request_quit()` concluem de imediato quando nada seria
perdido. Caso contrário, devolvem `Request::NeedsConfirmation` com um token, a ação
e os documentos afetados, para o frontend apresentar o diálogo. Um pedido novo
substitui o pendente.

`confirm(token, Decision::Cancel)` descarta o pedido sem mudanças.
`confirm(token, Decision::Discard)` executa a ação apenas se as revisões em risco
forem as mesmas do momento do pedido. Se houve nova edição, outro documento passou
a ter alterações ou o documento foi salvo, a confirmação vira `StaleConfirmation`
e o chamador pede de novo. Assim, um diálogo desatualizado nunca descarta trabalho
que o usuário não viu.

## Estado persistente e temporário

`snapshot()` extrai o `SessionSnapshot`: modo, caminhos dos documentos com origem em
arquivo e índice do ativo entre eles. Ficam de fora ciclo de vida, identificadores,
revisões, alterações não salvas, falhas de carregamento, confirmações pendentes e
documentos sem nome.

`EditorState::restore()` cria uma sessão nova em `Starting` com os caminhos em
`Loading`. Um modo escolhido no lançamento tem precedência sobre o do snapshot, e um
índice de ativo inválido é ignorado. Gravar o snapshot em disco cabe à integração
com `rats-config`.

## Limites desta frente

- A alternância de modo está descrita em [Modos de interface](modes.md).
- Os eventos de transição ainda não são registrados em log: a coleta depende do
  `rats-logging`.
- Recuperação de conteúdo após falha do processo (arquivos de recuperação) não faz
  parte desta frente.
