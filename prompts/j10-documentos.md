# Implementação do rats-editor — J.10 (Texto dos documentos)

Data: 27/12/2026. Origem: plano de integração aprovado por Beck em 26/12
(Claude Doc https://claude.ai/artifact/Snvg5hf17fPyowKxcxgFMR). Pela decisão 6, a
J.10 só começa depois de a Frente I ser mesclada (PR 11, mesclado em 27/12). PR só
é mesclado com o ok do Beck.

## Decisões que valem aqui

- `rte-core` continua sem dependências e `rte-text` continua sem conhecer o
  editor. A ligação fica na biblioteca `rats_editor` (`documents::Texts`).
- A revisão do estado é a fonte de "alterações não salvas"; o histórico do motor
  só a ajusta quando desfazer ou refazer volta ao texto salvo.

## Escopo

Carregar bytes em `TextEditor` (BOM, fim de linha padrão), editar registrando
revisões, desfazer e refazer até o ponto salvo, salvar e salvar como com ajustes,
conflitos, manter a versão do editor (`forget_saved`), recarregar, somente leitura,
documentos sem nome. Testes com arquivos temporários e documentação em
`docs/architecture/text-engine.md`.

## Validação

fmt, clippy `-D warnings` e test com `--workspace --jobs 5`, no stable e no 1.92;
`scripts/check-crates.sh`; `docs/build.sh` com `RUSTDOCFLAGS="-D warnings"`;
`git diff --check`.
