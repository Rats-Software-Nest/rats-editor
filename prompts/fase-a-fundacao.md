# Implementação do rats-editor — Fase A

## 1. Objetivo

Implemente integralmente a Fase A — Fundação estrutural do rats-editor, cujo executável é `rte`, seguindo as especificações aprovadas do ecossistema rats.

Aproveite a implementação estrutural anteriormente preparada em nuvem. Não reinicie o projeto desnecessariamente e não implemente funcionalidades que dependam de bibliotecas compartilhadas ainda pendentes.

## 2. Contexto obrigatório

Antes de realizar qualquer alteração:

- Leia integralmente `/home/jpbeckner/rats/AGENTS.md`.
- Leia os arquivos `AGENTS.md` específicos do projeto.
- Utilize `/home/jpbeckner/rats/software/projetos/rats-editor/` como diretório principal do projeto.
- Leia a documentação, as especificações e os planejamentos existentes.
- Verifique o estado atual do código e identifique possíveis alterações locais.
- Respeite todas as especificações oficiais do ecossistema rats.

### Fontes complementares

- Repositório: https://github.com/Rats-Software-Nest/rats-editor
- Pasta do projeto no Google Drive: https://drive.google.com/drive/folders/1Spl4WQicH0cwtvGz0T-gTvPBkwXw56QT
- Planejamento independente: https://docs.google.com/document/d/1l5x19xP3doL2dqi_8T3mm-CAI1VDczQU/edit
- Fundação Rust implementada em nuvem: https://drive.google.com/file/d/1eziyPoedR9ZKbUZwgFXYXo1oBckoob8x/view
- Prompt de fundação anterior: https://docs.google.com/document/d/1um2wQ_t9vi8zAOFJT1js0njwLhrx6KG3/edit

Recupere o código implementado em nuvem, analise sua qualidade e aproveite os componentes compatíveis com as especificações atuais. Caso alguma fonte esteja inacessível, registre a limitação e continue com o material disponível, sem sobrescrever trabalho existente.

## 3. Fluxo Git obrigatório

- Confirme a raiz do repositório e o remoto `origin`.
- Preserve todas as alterações locais existentes.
- Verifique as branches `main` e `develop`.
- Reconcilie eventuais divergências entre as branches sem perder commits.
- Atualize o clone principal na `develop` por fast-forward.
- Crie um worktree independente a partir da `develop` atualizada.
- Utilize preferencialmente a branch `feat/fase-a-fundacao`.
- Realize toda a implementação no worktree.
- Não faça push direto para `main` ou `develop`.

## 4. Escopo da Fase A

Implemente as dez atividades aprovadas:

### A.01 — Rust Edition

Atualize o projeto para Rust Edition 2024.

### A.02 — Versão mínima

Defina Rust 1.92 como versão mínima suportada, alinhando o projeto às bibliotecas compartilhadas do rats.

### A.03 — Estrutura modular

Consolide a seguinte estrutura, adaptando-a quando tecnicamente justificado:

```text
rats-editor/
├── src/
│   ├── main.rs
│   ├── lib.rs
│   ├── cli/
│   ├── app/
│   ├── editor/
│   ├── buffer/
│   ├── commands/
│   ├── workspace/
│   ├── config/
│   ├── frontend/
│   │   ├── tui/
│   │   └── gui/
│   ├── layout/
│   ├── modes/
│   ├── keymap/
│   └── error.rs
├── tests/
├── benches/
├── assets/
├── docs/
├── prompts/
├── .github/
│   └── workflows/
├── Cargo.toml
├── Cargo.lock
├── AGENTS.md
├── README.md
├── CHANGELOG.md
├── rustfmt.toml
└── .gitignore
```

Evite criar abstrações especulativas, módulos vazios desnecessários e implementações descartáveis.

### A.04 — Manifesto Cargo

Revise o `Cargo.toml`, garantindo:

- Nome do pacote: `rats-editor`.
- Nome do executável: `rte`.
- Edition 2024.
- Rust mínimo 1.92.
- Metadados corretos.
- Versionamento semântico.
- Dependências estritamente necessárias.
- Compatibilidade com as políticas de distribuição do rats.

Preserve a versão de desenvolvimento existente quando apropriado. Não publique uma release estável nesta etapa.

### A.05 — Interface CLI

Implemente ou revise os oito modos aprovados:

| Modo | Argumento longo | Argumento curto |
|---|---|---|
| Minimalista | `--minimal` | `-m` |
| Foco | `--focus` | `-f` |
| Desenvolvimento | `--dev` | `-d` |
| Escrita | `--write` | `-w` |
| Revisão | `--review` | `-r` |
| Worktree | `--worktree` | `-t` |
| Depuração | `--debug` | `-b` |
| Assistido | `--assist` | `-a` |

Mantenha independentes as três dimensões da aplicação:

- Frontend: TUI ou GUI.
- Modo de interface: oito modos aprovados.
- Perfil de edição: clássico, Vim, Helix, Emacs ou personalizado.

Garanta suporte aos argumentos e comportamentos já aprovados nas especificações.

Exemplos:

```bash
rte
rte .
rte arquivo.txt
rte -m arquivo.txt
rte --minimal arquivo.txt
rte -m --tui arquivo.txt
rte -m --gui arquivo.txt
rte --help
rte --version
```

Preserve caminhos de arquivos Linux que contenham caracteres não UTF-8.

Não simule funcionalidades ainda não implementadas.

### A.06 — Validação dos argumentos

- Garanta equivalência entre argumentos longos e curtos.
- Detecte modos mutuamente exclusivos.
- Detecte conflitos entre frontends.
- Trate argumentos desconhecidos.
- Trate argumentos incompletos.
- Suporte o separador `--`.
- Preserve códigos de saída apropriados.
- Forneça mensagens de erro claras.

### A.07 — Ajuda e versão

Implemente ou revise:

- `--help` e `-h`.
- `--version` e `-V`.
- Descrição da aplicação.
- Sintaxe dos comandos.
- Descrição dos modos.
- Exemplos de utilização.
- Mensagens consistentes com a identidade rats.

### A.08 — Testes automatizados

Crie ou revise testes unitários e de integração para:

- Parser CLI.
- Argumentos longos e curtos.
- Conflitos entre argumentos.
- Seleção dos modos.
- Seleção dos frontends.
- Perfis de edição.
- Caminhos de arquivos.
- Caminhos não UTF-8.
- Ajuda e versão.
- Códigos de saída.
- Tratamento de erros.
- Estado inicial da aplicação.

Os testes devem validar comportamentos reais, não apenas a existência de estruturas.

### A.09 — Tratamento de erros e logging

Consolide os tipos de erro da aplicação.

Garanta:

- Mensagens claras e contextualizadas.
- Propagação adequada de erros.
- Ausência de panics evitáveis.
- Preservação das causas originais.
- Separação entre erros de configuração, inicialização, argumentos e execução.
- Proteção de informações sensíveis.
- Preparação para integração futura com `rats-logging`.

Respeite a filosofia arquitetural oficial:

- Especificações definem padrões.
- Bibliotecas fornecem mecanismos.
- Aplicações definem políticas.
- Usuários controlam as configurações permitidas.

O rats-editor é responsável por definir suas políticas de logging e resolver os caminhos de armazenamento conforme a especificação oficial do ecossistema.

Não duplique o motor de logging que será fornecido pela biblioteca compartilhada.

### A.10 — Infraestrutura de CI/CD

Configure ou revise os workflows GitHub Actions conforme os padrões oficiais do rats.

Inclua verificações de:

- Formatação.
- Compilação.
- Testes.
- Clippy.
- Documentação Rustdoc.
- Documentação Sphinx.

Respeite a política de integração na `develop` e publicação de releases na `main`.

## 5. Documentação obrigatória

Todos os projetos rats devem possuir documentação automática utilizando Sphinx.

Leia a especificação oficial de documentação do ecossistema e implemente a estrutura aplicável, incluindo:

- Sphinx.
- MyST Markdown.
- Integração com Rustdoc.
- Documentação de arquitetura.
- Guia de desenvolvimento.
- Referência técnica.
- Guia de utilização.
- Changelog.
- Workflow de documentação.
- GitHub Pages, conforme a política oficial.

Utilize `rats-docs` caso a biblioteca ou infraestrutura compartilhada já esteja disponível e validada.

Não declare a documentação funcional sem validar sua geração.

Atualize também o README.md, CHANGELOG.md e os registros arquiteturais necessários.

## 6. Bibliotecas compartilhadas

Respeite o resultado aprovado da auditoria das bibliotecas compartilhadas.

Não implemente nesta fase substitutos para:

- `rats-text`
- `rats-rich-text`
- `rats-logging`
- `rats-input`
- `rats-terminal`
- `rats-wgpu`
- `rats-theme`
- `rats-config`
- `rats-widgets`
- `rats-layout`
- `rats-runtime`
- `rats-core`
- `rats-assets`

Não introduza dependências instáveis apenas para antecipar integrações.

Mantenha o código desacoplado e preparado para consumir versões estáveis das bibliotecas compartilhadas provenientes da `main`.

## 7. Restrições de escopo

Não implemente nesta fase:

- Motor de edição textual completo.
- Motor de renderização próprio.
- Emulador de terminal integrado.
- Motor de temas.
- Motor de layouts.
- LSP.
- DAP.
- Inteligência artificial.
- Sistema de extensões.
- Operações Git avançadas.
- Funcionalidades pertencentes às fases B a H.

A fundação precisa ser funcional, mas não precisa oferecer uma interface de edição completa.

## 8. Validação

Execute, no mínimo:

```bash
cargo fmt --all -- --check
cargo check --all-targets --all-features --jobs 5
cargo build --all-targets --all-features --jobs 5
cargo test --all-targets --all-features --jobs 5
cargo clippy --all-targets --all-features --jobs 5 -- -D warnings
cargo doc --no-deps --all-features --jobs 5
git diff --check
```

Preserve um paralelismo superior a cinco jobs caso já esteja configurado e existam recursos suficientes.

Valide também a geração da documentação Sphinx, a interface CLI e os códigos de saída do executável.

Corrija os problemas encontrados antes de considerar a implementação concluída.

## 9. Commit, push e integração

Após a implementação e validação:

- Revise integralmente o diff.
- Faça commits claros e organizados.
- Envie a branch de implementação ao GitHub.
- Abra um pull request com destino à `develop`.
- Realize code review.
- Resolva os apontamentos que bloqueiam a aprovação.
- Revise novamente caso o diff seja alterado.
- Verifique todos os checks obrigatórios.
- Faça merge somente após aprovação e sucesso dos checks.
- Caso exista algum bloqueio, mantenha o PR aberto e documente o motivo.
- Após o merge confirmado, atualize a `develop` local por fast-forward.
- Remova o worktree da implementação.
- Confirme sua remoção com `git worktree list`.

## 10. Backup e documentação do trabalho

Salve este prompt em:

`/home/jpbeckner/rats/software/projetos/rats-editor/prompts/fase-a-fundacao.md`

Crie a pasta caso necessário.

Sincronize com o Google Drive todos os arquivos Markdown criados ou modificados, incluindo o prompt, e toda a estrutura de diretórios do projeto, inclusive pastas vazias.

Preserve os nomes e caminhos relativos.

A estrutura local é a referência para a sincronização.

## 11. Critérios de aceite

A Fase A somente será considerada concluída quando:

- As dez atividades estiverem implementadas.
- O projeto compilar corretamente.
- Os testes estiverem aprovados.
- O Clippy não apresentar avisos.
- A formatação estiver correta.
- A documentação aplicável for gerada corretamente.
- Os argumentos CLI aprovados estiverem funcionais.
- Não houver duplicação de bibliotecas compartilhadas.
- O PR estiver revisado e aprovado.
- Os checks obrigatórios estiverem aprovados.
- O merge na `develop` estiver confirmado.
- O backup no Google Drive estiver atualizado.

## 12. Relatório final

Apresente um relatório contendo:

- Resumo da implementação.
- Estado individual das atividades A.01 a A.10.
- Arquivos criados e modificados.
- Decisões arquiteturais tomadas.
- Dependências utilizadas.
- Resultados reais da compilação.
- Quantidade e resultado dos testes.
- Resultados do Clippy.
- Resultado da geração da documentação.
- Commits realizados.
- Link do pull request.
- Resultado do code review.
- Estado dos checks e do merge.
- Estado do worktree.
- Estado da sincronização com o Google Drive.
- Bloqueios e pendências.

Não invente resultados de comandos ou testes. Diferencie claramente implementação, validação e integração.

Execute o trabalho efetivamente. Não se limite a produzir outro planejamento.

Ao concluir a Fase A, não inicie automaticamente a Fase B. Apresente o relatório para avaliação.