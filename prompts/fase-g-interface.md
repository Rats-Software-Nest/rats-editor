# Implementação do rats-editor — Frente G (Interface lógica)

Data: 24/12/2026. Origem: Beck pediu para começar a Frente G assim que o merge
da Frente F terminasse. Regra: PR só é mesclado com o ok do Beck.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md`,
  `funcionalidades.md` (seções 1, 2, 5 e 16) e os documentos de arquitetura das
  frentes B a F.
- Só biblioteca padrão. Não desenhar nada nem acessar disco: widgets são do
  `rats-widgets`, layout do `rats-layout`, GUI do `rats-wgpu`, símbolos do
  `rats-lsp`. Ignorar RBC, RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-g-interface` a partir da `develop`; PR para
`develop` com code review; mesclar apenas com autorização do Beck.

## Escopo — 13 atividades

1. IDs de painéis (`PanelId`, doze painéis em três áreas).
2. Visibilidade: região do modo, capacidade e painel escolhido.
3. Foco: diálogo > paleta > painel ou editor; volta ao editor se o painel some.
4. Painel ativo por área, lembrado entre modos.
5. Abas e grupos (`EditorGroups`): dividir, mover, fechar, sincronizar.
6. Notificações com gravidade e limite; avisos da configuração.
7. Diálogos: confirmação do estado com cancelar como padrão; fila de mensagens.
8. Status com itens de ID estável.
9. Paleta com prefixos do catálogo e busca aproximada.
10. Explorador lógico a partir de entradas, sem disco.
11. Modelo de documentos (`DocumentView`).
12. Contratos de atualização (`observe` + `take_changes` por `Part`).
13. Testes (`tests/interface.rs`).

## Validação

fmt, check, build, test, test --doc, clippy `-D warnings`, `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`, `git diff --check`, todos com `--jobs 5`; testes
também com Rust 1.92.
