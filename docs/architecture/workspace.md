# Organização em crates (I.00)

Desde a atividade I.00 do plano de integração, o repositório é um workspace com três
crates. A divisão prepara a entrada das bibliotecas rats (Frentes I e K) e do motor
de texto (Frente J) sem que o núcleo passe a depender delas.

| Crate | Papel | Pode depender de |
| --- | --- | --- |
| `rte-core` | Estado, documentos, modos, comandos, configurações, interface lógica, segurança e diagnóstico | só a biblioteca padrão |
| `rte-text` | Motor de texto simples: buffer, Unicode, cursor, seleção, edição e histórico | bibliotecas genéricas, nunca `rte-core` nem `rats-editor` |
| `rats-editor` (binário `rte`) | Disco, configuração em arquivo, logs e frontends | `rte-core`, `rte-text` e as bibliotecas rats |

Os três compartilham versão, edição, MSRV e repositório pela seção
`[workspace.package]` do `Cargo.toml` da raiz.

## Fronteiras verificadas pelo CI

O script `scripts/check-crates.sh` roda no CI e falha quando:

- `rte-core` ganha qualquer dependência;
- `rte-text` passa a depender de `rte-core` ou do `rats-editor`, o que impediria
  extraí-lo como biblioteca compartilhada com o rats-writer;
- os módulos de `rte-core` formam um ciclo (`scripts/module-graph.py`).

`scripts/module-graph.py --print` mostra o mapa atual de dependências entre os
módulos do núcleo.

## Camadas do núcleo

A divisão desfez as dependências mútuas apontadas na
[revisão arquitetural](review.md):

- `identity` guarda a identificação de `rte`, antes em `app`, e é usada por
  configuração e diagnóstico.
- `paths` guarda as operações de caminho que não acessam o disco (normalização,
  nome final e exibição sem perdas), usadas por `app` e por `security`.
- `error` ficou com o trait `ErrorCode` e os erros sem dono (argumentos e
  configuração de inicialização). Cada módulo passou a definir os próprios erros:
  `app::StateError` e `app::InitializationError`, `config::SettingError`,
  `ui::UiError`, `security::PathError` e `security::AuthorizationError`.
- `AppError`, que reúne as falhas do executável, mora no crate `rats-editor`.

Módulos sem dependências: `error`, `frontend`, `identity`, `keymap`, `modes`,
`paths` e `workspace`. Os demais apontam só para baixo, sem ciclos.
