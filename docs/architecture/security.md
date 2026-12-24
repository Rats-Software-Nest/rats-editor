# Segurança e qualidade (Frente H)

A Frente H fecha o plano independente. Ela padroniza erros e diagnósticos,
protege dados sensíveis, define o acesso a arquivos e a autorização de operações
externas, e prepara o contrato com o `rats-logging`. Como nas outras frentes, o
editor decide as políticas e não acessa o disco: quem lê arquivos informa os
fatos e respeita a decisão.

## Erros

Todo erro público implementa `ErrorCode`, com um código estável no formato
`área.motivo` (`state.closed`, `setting.out-of-range`, `store.conflict`…). Erros
que embrulham outros (`UiError::State`, `CommandError::State`,
`InitializationError::State`) devolvem o código do erro interno. As mensagens
citam documentos pelo identificador e nunca repetem caminhos nem valores
digitados. Todos os erros são `Send + Sync + 'static`.

## Diagnósticos e dados sensíveis

`Diagnostic` junta nível, código, mensagem e campos tipados (`Text`,
`Integer`, `Path`, `Sensitive`). O `Redactor` transforma o diagnóstico num
`LogRecord`:

- `Path` vira `[REDACTED]`, a menos que `logging.record-paths` esteja ligado.
  Nesse caso, caminhos dentro da pasta pessoal aparecem como `~/…`.
- `Sensitive` é sempre `[REDACTED]`.
- Caracteres de controle viram `\u{…}`, para que um texto não forje linhas de log
  nem escapes de terminal.
- Textos com mais de 1024 caracteres são cortados com `…`. Acima de 16 campos, os
  demais são contados em `omitted_fields`.

Os limites e o marcador são os mesmos do `rats-logging`. `DiagnosticLog` filtra
pelo nível da política e entrega o registro a um `LogSink`. Hoje o sink disponível
é o `MemorySink`.

## Contrato com o rats-logging

`LogContract` traduz a `LoggingPolicy` para os campos do `rats-logging`:

| Contrato | rats-logging |
| --- | --- |
| `application` (`rats-editor`) | `Config::application` |
| `session_id` | `Config::session_id` |
| `level` | nível padrão do filtro |
| `file` (`<diretório>/rte.log`) | `Destination::file` |
| `max_bytes` | `FilePolicy::max_bytes` |
| `retain_age` | `FilePolicy::retain_age` |
| `daily` | `FilePolicy::daily` |
| `redact_fields` (`path`, `target`, `workspace`) | `Config::redact_fields` |

Com `record_paths` ligado, `redact_fields` fica vazio. A integração vai trocar o
`MemorySink` por um sink que emite eventos `tracing` com `event = <código>`.
Essa troca não muda nenhuma política.

## Caminhos

`security::paths::validate` só aceita caminhos absolutos, sem byte nulo, com até
4096 bytes no total e até 255 bytes por nome, que são os limites do Linux. Bytes
que não são UTF-8 são aceitos. O editor preserva o caminho original de ponta a
ponta: estado, abas, snapshot e busca por caminho.

`security::paths::display` é a forma de mostrar um caminho sem perder nada. Bytes
inválidos aparecem como `\xNN`, caracteres de controle como `\u{…}` e a barra
invertida como `\\`. Nomes de documentos, títulos de abas e a paleta passaram a
usar essa função no lugar de `to_string_lossy`, que trocava bytes por `�` e
deixava dois arquivos diferentes com o mesmo nome na tela.

## Acesso a arquivos

`AccessPolicy` vem das configurações de segurança e da raiz do workspace:

- caminho inválido é recusado;
- link simbólico dentro do workspace que aponta para fora dele é recusado, a menos
  que `security.follow-external-symlinks` esteja ligado. A comparação usa caminhos
  normalizados, então `..` não engana a regra;
- arquivo acima de `security.large-file-limit-mib` pede confirmação;
- abrir um arquivo de fora do workspace, sem link, continua permitido, porque é o
  uso normal de um editor.

`check_save` aplica as mesmas regras de caminho e de link antes de gravar.

## Confirmação destrutiva

Os testes conferem que fechar, fechar outros, fechar todos, recarregar e sair
pedem confirmação quando há alterações. Cancelar preserva tudo, e uma
confirmação desatualizada nunca descarta trabalho mais novo. Também conferem que
só esses cinco comandos declaram `may_confirm`. Na interface, o botão padrão do
diálogo é sempre o que cancela.

## Autorização de operações externas

`Authorizer` controla processos e acesso à rede. Com
`security.external-processes = deny`, pedidos de processo são recusados na hora.
Com `ask`, e para a rede sempre, cada pedido fica pendente até o usuário
responder. Uma autorização (`Grant`) vale para uma única execução: não pode ser
copiada e é consumida ao ser usada. Responder de novo a um pedido já respondido é
recusado. Não existe "permitir sempre". Como a Frente F já garante, um workspace
não consegue mudar essa configuração.

## Testes

- `tests/security.rs`: códigos de erro, redação, limites, contrato de log,
  caminhos (inclusive não UTF-8), acesso, confirmações e autorização.
- `tests/integration.rs`: dois cenários de ponta a ponta, do CLI e das camadas de
  configuração até a paleta, o diálogo de confirmação, a autorização e o log sem
  caminhos.
