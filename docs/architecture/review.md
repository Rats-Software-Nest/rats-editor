# Revisão arquitetural (H.13)

Revisão feita ao concluir as frentes A a H do plano independente, em 24/12/2026.

## Estado

O crate usa só a biblioteca padrão, `#![forbid(unsafe_code)]`, Rust 2024 e MSRV
1.92. São 161 testes (unitários, de integração e do executável), e o CI roda
fmt, clippy com `-D warnings`, testes no stable e no 1.92, Sphinx e Rustdoc.

| Módulo | Papel | Depende de |
| --- | --- | --- |
| `cli` | Argumentos e ajuda | `error`, `frontend`, `keymap` |
| `modes` | Oito modos, capacidades e regiões | nada (só links de documentação) |
| `app` | Estado central, documentos, abas, sessão, armazenamento | `cli`, `config`, `error`, `modes`, `security`, `workspace` |
| `commands` | Registro e execução de comandos | `app`, `error`, `modes` |
| `config` | Configurações, camadas e política de logs | `app`, `cli`, `error`, `frontend`, `keymap`, `modes` |
| `ui` | Interface lógica | `app`, `commands`, `config`, `error`, `modes`, `security` |
| `security` | Caminhos, acesso e autorização | `app`, `config`, `error` |
| `diagnostics` | Diagnósticos, redação e contrato de log | `app`, `config`, `error`, `security` |
| `error` | Tipos de erro e códigos | tipos de vários módulos |

## O que está bom

- O núcleo não depende de frontend: modos, estado, comandos e interface lógica
  são testáveis sem TUI nem GUI.
- Mudanças de estado passam por métodos que validam a transição e não alteram
  nada quando recusam, com uma exceção documentada (confirmação desatualizada).
- Nenhum módulo acessa o disco. Leitura e gravação passam por `DocumentStore`,
  e o explorador e a política de acesso recebem fatos de fora.
- Dados sensíveis têm um caminho único de saída (`Redactor`), e as mensagens de
  erro não carregam caminhos.
- Os identificadores estáveis (modos, regiões, comandos, painéis, chaves de
  configuração, códigos de erro) formam o vocabulário que as bibliotecas vão
  consumir.

## Pontos de atenção

1. **Dependências mútuas entre módulos** (resolvido na I.00, ver
   [organização em crates](workspace.md)). `app` e `config` usam um ao outro
   (`IDENTITY` e `normalize` de um lado, `Settings` do outro), e o mesmo acontece
   com `app` e `security`. Dentro de um crate isso compila, mas dificulta separar
   o núcleo em crates no futuro. Sugestão: mover `IDENTITY` e os utilitários de
   caminho para um módulo de base sem dependências.
2. **`error` centralizado** (resolvido na I.00: cada módulo define os próprios
   erros). O módulo conhece tipos de quase todos os outros. Isso
   funciona enquanto o crate for único. Ao dividir, cada erro deve morar no
   módulo que o produz.
3. **Paleta recalcula os resultados.** `results` e `accept` refazem a busca a cada
   chamada. Para catálogos grandes (símbolos do projeto), a paleta precisará de
   cache por consulta.
4. **`Interface::observe` compara abas inteiras.** É simples e correto, mas o custo
   cresce com o número de documentos. Quando o motor de texto chegar, vale trocar
   por revisões numeradas no estado.
5. **Persistência ainda ausente.** Resolvido na Frente I: configuração, sessão e
   recentes são lidos e gravados em disco (veja `platform.md`).

## Próximos passos fora do plano independente

- Integrar `rats-config` (leitura das camadas e do snapshot), `rats-logging`
  (sink real a partir do `LogContract`) e `rats-text` (conteúdo dos documentos).
- Implementar o adaptador de disco de `DocumentStore`, que preenche `FileFacts`
  e respeita `AccessPolicy`.
- Frontends TUI e GUI consumindo `ui::Interface` com o contrato
  `observe`/`take_changes`.
