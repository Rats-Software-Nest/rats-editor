# Fundação estrutural Rust — Fase 0.2.1

Escopo aprovado: estrutura inicial de rte, oito aliases, TUI/GUI e cinco perfis independentes. Sem novas dependências até auditoria. O parser usa OsString para preservar caminhos Linux não UTF-8. Modos e apresentação conflitantes são rejeitados. O estado permite trocar modos sem descartar identidade do buffer ou alvo do workspace. Frontends retornam erro explícito de indisponibilidade; não editam arquivos. O motor textual, configuração persistente e logging estruturado ficam pendentes; erros iniciais são enviados a stderr. Não há acesso a conteúdo de arquivos nesta fundação.

Decisões provisórias: Rust 2021, versão 0.1.0-alpha.1, defaults minimal/TUI/clássico, parser std sem crates, CI local ao repositório até verificar workflows compartilhados. Cargo.lock preparado manualmente, precisa ser confirmado por Cargo. CI não executada; não publicar release.

Base remota consultada: develop 9166a4a0cc2143d77cb1266fa1e7731904fb4c8e; árvore abd4166f6e4284fdc829614592985fd7b84d3f7a. Snapshot local reproduz a árvore, mas não o histórico assinado. Git direto indisponível (DNS), Cargo/rustc ausentes, AGENTS.md local indisponível. A cópia Drive foi consultada. Aplicar patch em worktree real após reconciliar main/develop; validar fmt, clippy, test e build --locked --jobs 5; abrir PR para develop, revisar e exigir checks. Não houve push/merge.

## Continuidade

Este registro descreve o snapshot recuperado da nuvem. A
[arquitetura da Fase A](architecture/foundation.md) documenta as decisões atuais
e o [guia de desenvolvimento](development/contributing.md) registra a validação
reproduzível para o código consolidado.
