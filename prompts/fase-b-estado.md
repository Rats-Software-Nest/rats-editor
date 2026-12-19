# Implementação do rats-editor — Frente B (Estado da aplicação)

Data: 19/12/2026. Origem: Beck aprovou começar a próxima frente do plano
independente aprovado em 18/12/2026 (`plano-implementacao-independente.md`,
frentes A–H). A Fase A já está na `develop` (PR 1).

## Contexto obrigatório

- Ler `/home/jpbeckner/rats/AGENTS.md`, o `AGENTS.md` do projeto, o plano
  independente e `docs/architecture/foundation.md`.
- Usar as bibliotecas rats da `main` como estão; não criar substitutos para
  `rats-text`, `rats-config`, `rats-logging` ou outras bibliotecas.
- Ignorar RBC, RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-b-estado` a partir da `develop` atualizada, PR para
`develop`, autorrevisão do diff (zero aprovações de terceiros, exceção autorizada
em 18/12/2026), checks obrigatórios antes do merge.

## Escopo — 12 atividades

1. Identificação da aplicação (nome, executável, versão, diretório).
2. Inicialização e encerramento (ciclo de vida com transições validadas).
3. Estado central independente do frontend.
4. IDs de documentos (monotônicos, sem reutilização) e de sessões.
5. Documentos abertos (sem nome e com caminho nativo).
6. Documento ativo, com escolha de vizinho ao fechar.
7. Alterações não salvas por revisão atual e revisão salva.
8. Solicitações de fechamento de documento e de encerramento.
9. Confirmação destrutiva com token, recusando confirmações desatualizadas.
10. Carregamento, erro (sem caminho na mensagem) e nova tentativa.
11. Estado persistente (snapshot em memória) versus temporário.
12. Testes de todas as transições.

## Fora do escopo

Leitura e gravação de arquivos, duplicatas, abas e metadados (Frente E),
alternância de modos (Frente C), comandos (Frente D), persistência em disco
(`rats-config`), coleta de logs (`rats-logging`), conteúdo textual (`rats-text`).

## Validação

```sh
cargo fmt --all -- --check
cargo check --locked --all-targets --all-features --jobs 5
cargo build --locked --all-targets --all-features --jobs 5
cargo test --locked --all-targets --all-features --jobs 5
cargo test --locked --doc --all-features --jobs 5
cargo clippy --locked --all-targets --all-features --jobs 5 -- -D warnings
RUSTDOCFLAGS="-D warnings" docs/build.sh
git diff --check
```

Testar também com Rust 1.92. Não alegar resultados sem execução. Ao concluir, não
iniciar a Frente C automaticamente; apresentar relatório.
