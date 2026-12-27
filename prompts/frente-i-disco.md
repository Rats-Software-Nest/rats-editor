# Implementação do rats-editor — Frente I (Disco, configuração e logs)

Data: 27/12/2026. Origem: plano de integração aprovado por Beck em 26/12
(Claude Doc https://claude.ai/artifact/Snvg5hf17fPyowKxcxgFMR). Beck mandou
começar a implementação; PR só é mesclado com o ok dele.

## Decisões que valem aqui

- `rte-core` continua só com a biblioteca padrão. A integração fica na
  biblioteca `rats_editor` (módulo `platform`) do pacote do executável.
- `rats-config` tag v0.1.1 e `rats-logging` tag v0.1.0, por Git.
- Arquivos que não são UTF-8 abrem somente leitura (decisão 4).
- Alterações externas por foco e intervalo, sem observador (decisão 5).

## Escopo (I.01 a I.12)

1. Dependências; 2–4. `FsStore` (leitura, marca, salvamento atômico, conflito,
permissões, links, somente leitura) e codificação; 5. `ExternalChecks`;
6. raiz do workspace e listagem; 7. configuração do usuário e do workspace em
camadas; 8. sessão; 9. recentes; 10. logs com `rats-logging`; 11. testes com
diretórios temporários; 12. documentação (`docs/architecture/platform.md`).

## Validação

fmt, clippy `-D warnings` e test com `--workspace --jobs 5`, no stable e no 1.92;
`scripts/check-crates.sh`; `docs/build.sh` com `RUSTDOCFLAGS="-D warnings"`;
`git diff --check`. Execução manual do `rte` com `HOME` temporário para conferir
o log gerado.
