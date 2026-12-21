# Implementação do rats-editor — Frente E (Documentos)

Data: 21/12/2026. Origem: Beck pediu para retomar o rats-editor pela Frente E do
plano independente aprovado em 18/12/2026, depois das frentes A–D na `develop`.
Regra: PR só é mesclado com o ok do Beck.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md` e os
  documentos de arquitetura das frentes B, C e D.
- Só biblioteca padrão. Não antecipar `rats-text` nem `rats-config`. Ignorar RBC,
  RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-e-documentos` a partir da `develop`; PR para `develop`
com code review; mesclar apenas com autorização do Beck.

## Escopo — 13 atividades

1. Identificação (ID da sessão e chave de caminho).
2. Caminhos normalizados lexicalmente, preservando o original.
3. Documentos sem nome numerados sem reutilização.
4. Metadados (nome, fixação, somente leitura, marca, tamanho, mudança externa).
5. Duplicatas: abrir de novo ativa o existente; `save_as` recusa caminho aberto.
6. Recentes em memória, sem repetição e com limite.
7. Documento ativo e ordem de ativação.
8. Abas com títulos que distinguem homônimos.
9. Ordenação e fixação, mantendo grupos.
10. Pedidos de abertura e fechamento (outros, todos) com confirmação.
11. Contrato `DocumentStore` e fluxos de leitura e salvamento.
12. Conflitos externos: detecção, manter ou recarregar.
13. Testes com documentos simulados (`MemoryStore`).

## Validação

fmt, check, build, test, test --doc, clippy `-D warnings`, `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`, `git diff --check`, todos com `--jobs 5`; testes
também com Rust 1.92.
