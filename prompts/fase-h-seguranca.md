# Implementação do rats-editor — Frente H (Segurança e qualidade)

Data: 24/12/2026. Origem: Beck aprovou começar a Frente H, última do plano
independente, depois do merge da Frente G. Regra: PR só é mesclado com o ok do
Beck.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md` e os
  documentos de arquitetura das frentes B a G.
- Contrato do `rats-logging` (main, v0.1.0): `Config`, `FilePolicy`,
  `Sensitive`, marcador `[REDACTED]`, limites de 1024 caracteres e 16 campos.
- Só biblioteca padrão. Não acessar disco nem iniciar processos. Ignorar RBC,
  RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-h-seguranca` a partir da `develop`; PR para
`develop` com code review; mesclar apenas com autorização do Beck.

## Escopo — 13 atividades

1. Erros: `ErrorCode` com códigos estáveis em todos os tipos.
2. Diagnósticos: `Diagnostic`, `DiagnosticLog`, `LogSink`, `MemorySink`.
3. Acesso a arquivos: `AccessPolicy` com `FileFacts`.
4. Confirmação destrutiva: auditoria e testes de todas as ações.
5. Caminhos: validação de absoluto, nulo e limites.
6. Caminhos não UTF-8: exibição sem perdas e preservação de ponta a ponta.
7. Dados sensíveis: `Redactor` com `record-paths`, `~` e escapes.
8. Autorização de operações externas: `Authorizer` com `Grant` de uso único.
9. Contrato rats-logging: `LogContract`.
10. Regressão: `tests/security.rs`.
11. Integração: `tests/integration.rs`.
12. Documentação: `docs/architecture/security.md`.
13. Revisão arquitetural: `docs/architecture/review.md`.

## Validação

fmt, check, build, test, test --doc, clippy `-D warnings`, `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`, `git diff --check`, todos com `--jobs 5`; testes
também com Rust 1.92.
