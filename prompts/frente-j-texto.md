# Implementação do rats-editor — Frente J (Motor de texto)

Data: 26/12/2026. Origem: Beck aprovou o plano de integração e as seis recomendações
(Claude Doc https://claude.ai/artifact/Snvg5hf17fPyowKxcxgFMR) e mandou começar a
implementação. Regra: PR só é mesclado com o ok do Beck.

## Decisões que valem aqui

- O motor mora no crate `rte-text`, sem depender de `rte-core` nem do `rats-editor`
  (verificado por `scripts/check-crates.sh`), para virar biblioteca compartilhada
  com o rats-writer na Fase 1 dele. O nome rats-text está aposentado.
- Buffer com `ropey` 1.6.1 (sem `unicode_lines` nem `cr_lines`) atrás do trait
  `TextStorage`.
- A J.10 (buffer dentro do `Document`) só entra depois de a Frente I ser mesclada.
- Branch empilhada sobre `feat/i00-workspace` (PR 9); rebase na `develop` depois
  do merge dele.

## Escopo (J.01 a J.13, menos J.10)

1. Crate e fronteira; 2. buffer; 3. Unicode (grafemas, largura, tabulação);
4. posições; 5. cursor e seleção (um cursor; múltiplos depois); 6. operações de
edição como transações; 7. histórico com agrupamento; 8. busca literal; 9. fim de
linha e ajustes ao salvar; 11. medições com 1 MB e 50 MB (`examples/medir.rs`);
12. testes de propriedade (proptest) e casos com emoji, acentos combinantes e texto
da direita para a esquerda; 13. documentação (`docs/architecture/text-engine.md`).

## Validação

fmt, check, build, test, test --doc e clippy `-D warnings` com `--workspace` e
`--jobs 5`, no stable e no 1.92; `scripts/check-crates.sh`; `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`; `git diff --check`.
