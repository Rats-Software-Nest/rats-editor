# Prompt 00 — Fundação do rats-editor

Data: 18/12/2026. Escopo aprovado: inicializar a estrutura, preparar Git e CI/CD, sem implementar ainda o motor textual. O primeiro marco funcional será o modo minimalista.

## Pré-condições e estado remoto verificado

- Ler `/home/jpbeckner/rats/AGENTS.md` e reconciliar com o AGENTS.md do Drive (17/12/2026). Consultar especificação oficial, filosofia-de-modos.md, funcionalidades.md e planejamento-implementacao.md.
- Confirmar raiz Git em `/home/jpbeckner/rats/software/projetos/rats-editor` e origin `https://github.com/Rats-Software-Nest/rats-editor.git`. Não sobrescrever alterações locais.
- Em 18/12/2026: develop aponta para `9166a4a0cc2143d77cb1266fa1e7731904fb4c8e` (README apenas); main aponta para `eae87afa37468ca3f0756904d60df9037f5ae563` (correção do nome, descendente de develop). Ambas sem proteção no retorno consultado; main era a branch padrão na última consulta. Revalidar antes de qualquer operação.
- Reconciliar a correção de nome de main em develop por PR ou fluxo de integração autorizado; não forçar refs. Depois atualizar clone original em develop exclusivamente por fast-forward e criar worktree separado e branch `feat/foundation` a partir dela.

## Entrega

1. Preservar README e expandir com propósito, estado real e links à documentação. Criar AGENTS.md específico, CHANGELOG.md, Cargo.toml, Cargo.lock, src/main.rs, .gitignore, rustfmt.toml e diretórios tests/, benches/, docs/, prompts/, assets/ e .github/workflows/ conforme necessidade. Git não registra diretórios vazios; usar arquivos de documentação ou marcadores quando necessário e preservar no backup.
2. Criar binário `rte` com bootstrap mínimo, sem alegar editor funcional. Rust, Linux prioritário, TUI/GUI sobre núcleo comum, sem dependências de bibliotecas ainda não auditadas. Não criar novos repositórios de bibliotecas.
3. Registrar os oito modos aprovados e seus aliases: minimalista `--minimal`/`-m`, foco `--focus`/`-f`, desenvolvimento `--dev`/`-d`, escrita `--write`/`-w`, revisão `--review`/`-r`, worktree `--worktree`/`-t`, depuração `--debug`/`-b`, assistido `--assist`/`-a`. Modos mutuamente exclusivos no lançamento; alternância futura sem perder contexto. TUI/GUI e keymaps independentes. Não prometer flags funcionais antes dos testes de implementação.
4. Verificar workflows reutilizáveis reais de Rats-Software-Nest/.github antes de referenciá-los. CI para PRs em develop e main: fmt, clippy, testes e build --locked quando aplicável. Cargo com pelo menos cinco jobs quando possível. Release apenas a partir da main após promoção aprovada; não publicar release vazia. Registrar pendências de proteção e branch padrão se ferramentas/permissões não permitirem alterações.
5. Validar `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked --jobs 5 -- -D warnings`, `cargo test --locked --jobs 5`, `cargo build --locked --jobs 5`. Adaptar conforme recursos e registrar resultados. Não alegar validação sem execução.
6. Commit, push e PR para develop. Revisar versão final do diff, resolver apontamentos bloqueantes; merge somente após revisão aprovada e checks obrigatórios. Após confirmação, preservar alterações necessárias, remover worktree e verificar git worktree list. Definir develop como padrão e proteger develop/main contra push direto quando suportado, exigindo revisão e checks.
7. Replicar Markdown e estrutura de diretórios no Drive mantendo caminhos. Não apagar documentos prévios. Registrar estado, bloqueios, decisões e próximos passos.

## Critério de conclusão

Infraestrutura compilável, build reproduzível, CI verificada, documentação sincronizada, PR aprovado e integrado seguindo a política. Se qualquer condição falhar, manter PR aberto (se criado) e reportar bloqueio. Seguir então para auditoria das bibliotecas (0.3); não antecipar implementação do motor textual sem os contratos.
