# Instruções do ecossistema rats

- Ao criar ou atualizar um prompt de implementação, salve-o em `prompts/`, na raiz do projeto que será implementado. Crie a pasta quando salvar o primeiro prompt do projeto.

## Git e GitHub

- Todo projeto de software do rats deve ter um repositório Git local próprio e um repositório correspondente no GitHub na organização Rats-Software-Nest. Antes de editar, confirme a raiz com `git rev-parse --show-toplevel` e confira o remoto `origin`. Inicialize o Git local se necessário. Se faltar o repositório remoto, configure ou crie o correspondente conforme o acesso e a autorização disponíveis.
- Use `develop` como branch principal de integração e branch padrão no GitHub. Para repositórios novos, inicialize com `git init -b develop`. Em repositórios existentes, preserve o histórico ao configurar `develop`.
- Mantenha o clone original de cada projeto sempre na `develop`. Atualize-o a partir de `origin/develop` por fast-forward. Faça cada implementação em um worktree Git separado, com branch própria criada a partir da `develop` atualizada. Valide a mudança, faça commit, envie a branch ao GitHub e abra um PR com base em `develop`. Faça o code review do diff e resolva os apontamentos que bloqueiam a aprovação. Faça o merge pelo PR após a aprovação da revisão e o sucesso dos checks obrigatórios. Se o diff mudar após a aprovação, revise a versão atualizada. Mantenha o PR aberto e informe o bloqueio se algum requisito ficar pendente.
- Assim que o PR estiver confirmado como mesclado na `develop`, remova o worktree da implementação com `git worktree remove` e confirme a remoção com `git worktree list`. Se houver alterações locais ou arquivos ainda necessários, preserve-os, informe o impedimento e conclua a remoção assim que forem preservados com segurança.
- Configure, quando houver permissões e suporte no GitHub, proteção da `develop` para impedir push direto e exigir PR, revisão aprovada e os checks de CI aplicáveis. Verifique a configuração no repositório.

## Compilação Rust

- Em comandos Cargo que compilam código, use pelo menos cinco jobs quando o ambiente comportar essa concorrência, por exemplo, `cargo build --jobs 5`. Preserve valores maiores já configurados e reduza a concorrência se houver limite de recursos ou falha associada ao paralelismo.

## Escopo do rats-editor

- Preserve a independência entre modo de interface, frontend e perfil de edição.
- Use versões estáveis das bibliotecas compartilhadas, provenientes da `main` ou de tags, após validar seus contratos.
- Valide Sphinx, MyST e Rustdoc com o código. Publique releases da `main` após promoção aprovada.
- Espelhe os Markdown e a estrutura de diretórios do projeto no Drive. Registre as funcionalidades disponíveis com base no comportamento validado.
