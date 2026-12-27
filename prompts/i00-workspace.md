# Implementação do rats-editor — I.00 (Organização em crates)

Data: 26/12/2026. Origem: Beck aprovou em 26/12 o plano de integração (Frentes I, J e K,
Claude Doc https://claude.ai/artifact/Snvg5hf17fPyowKxcxgFMR) e as seis recomendações da
análise de decisões, e pediu para começar a implementação. Regra: PR só é mesclado com o
ok do Beck.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto e `docs/architecture/review.md` (pontos de atenção 1 e 2).
- Decisão 3 do plano: dividir o repositório antes de entrar qualquer biblioteca externa,
  com `rte-core` só com a biblioteca padrão.
- Decisão 1: o motor de texto mora no crate `rte-text`, que não pode depender de nenhum
  tipo do editor, para ser extraído como biblioteca compartilhada quando o rats-writer
  chegar à Fase 1.

## Fluxo Git

Worktree e branch `feat/i00-workspace` a partir da `develop`; PR para `develop` com code
review; mesclar apenas com autorização do Beck.

## Escopo

1. Workspace com `rte-core` (o código das frentes A–H), `rte-text` (só a fronteira) e o
   pacote `rats-editor` com o binário `rte`; versão, edição, MSRV e repositório em
   `[workspace.package]`.
2. Desfazer os ciclos entre módulos: `identity` e `paths` como módulos de base; cada
   módulo define os próprios erros; `AppError` vai para o executável.
3. `IDENTITY.name` fixo em `rats-editor` (antes vinha de `CARGO_PKG_NAME`).
4. `scripts/check-crates.sh` e `scripts/module-graph.py` no CI.
5. CI, release e `docs/build.sh` com `--workspace`; Rustdoc de `rte_core` e `rte_text`.
6. Documentação: `docs/architecture/workspace.md`, revisão arquitetural, README,
   CHANGELOG e guia de desenvolvimento.

Sem mudança de comportamento: os 161 testes continuam passando.

## Validação

fmt, check, build, test, test --doc e clippy `-D warnings` com `--workspace` e
`--jobs 5`, no stable e no 1.92; `scripts/check-crates.sh`; `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`; `git diff --check`.
