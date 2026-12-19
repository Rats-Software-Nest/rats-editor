# Implementação do rats-editor — Frente C (Modos)

Data: 19/12/2026. Origem: Beck aprovou começar a próxima frente do plano
independente aprovado em 18/12/2026, depois do merge da Frente B (PR 2).
Instrução adicional: deixar o PR aberto até Beck mandar mesclar.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md`,
  `filosofia-de-modos.md` e `funcionalidades.md` (Drive, pasta rats).
- Usar só a biblioteca padrão e as libs rats da `main`; não antecipar
  `rats-layout`, `rats-input` ou `rats-config`. Ignorar RBC, RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-c-modos` a partir da `develop` atualizada; PR para
`develop` com autorrevisão; não mesclar sem ordem do Beck.

## Escopo — 11 atividades

1. Registro dos oito modos (id, nome, finalidade, argumentos).
2. Aliases longos e curtos derivados do registro.
3. Capacidades lógicas por modo, sem iniciar serviços nem autorizar ferramentas.
4. Visibilidade lógica de regiões por modo; avisos críticos nunca ocultáveis.
5. Estado inicial com a precedência CLI, snapshot, padrão.
6. Alternância dinâmica com relatório de capacidades ganhas e perdidas.
7. Preservação de documentos, ativo, revisões e confirmações na troca; ajustes de
   visibilidade guardados por modo.
8. Independência de frontend.
9. Independência de perfil de edição.
10. Contrato de restauração no snapshot (modo e ajustes, IDs estáveis).
11. Testes.

## Validação

Mesmos comandos da Frente B (fmt, check, build, test, test --doc, clippy -D
warnings, `docs/build.sh` com `RUSTDOCFLAGS="-D warnings"`, `git diff --check`),
todos com `--jobs 5`, e testes também com Rust 1.92.
