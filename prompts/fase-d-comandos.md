# Implementação do rats-editor — Frente D (Comandos)

Data: 19/12/2026. Origem: Beck pediu para iniciar a Frente D do plano
independente aprovado em 18/12/2026, depois do merge da Frente C (PR 3).

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md`,
  `docs/architecture/application-state.md` e `docs/architecture/modes.md`.
- Especificação do `rats-actions` (Drive, etapa 5, ponto 1: campos do registro
  universal). Não antecipar a biblioteca; alinhar os metadados a ela.
- Só biblioteca padrão. Ignorar RBC, RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-d-comandos` a partir da `develop`; PR para `develop`
com code review; mesclar apenas com autorização do Beck.

## Escopo — 12 atividades

1. IDs estáveis `categoria.ação`.
2. Registro com rejeição de IDs duplicados.
3. Metadados e descrições.
4. Categorias.
5. Argumentos tipados e validados.
6. Disponibilidade com motivo.
7. Execução validada, sem alterar o estado em caso de erro.
8. Navegação entre documentos.
9. Comandos de modo e de layout.
10. Abertura, fechamento e encerramento com confirmação.
11. Contrato de histórico com inverso para comandos reversíveis.
12. Testes e erros.

## Validação

fmt, check, build, test, test --doc, clippy `-D warnings`, `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`, `git diff --check`, todos com `--jobs 5`; testes
também com Rust 1.92.
