# rats-editor

Editor nativo de texto e código do ecossistema rats. O executável é `rte`.

A Fase A entrega a fundação em Rust e a seleção de oito modos de interface, dois
frontends e cinco perfis de edição. Abrir e editar arquivos depende da implementação
dos frontends. O CLI sinaliza essa indisponibilidade quando recebe um pedido válido
de lançamento.

A Frente B acrescenta o estado central em memória: ciclo de vida, documentos
abertos e ativo, alterações não salvas, confirmação antes de descartar trabalho,
falhas de carregamento com nova tentativa e snapshot da sessão. Esse estado ainda
não está ligado a leitura de arquivos nem a um frontend.

A Frente C acrescenta a troca de modo sem reiniciar, com capacidades e regiões
visíveis próprias de cada modo e ajustes de visibilidade lembrados por modo.

A Frente D acrescenta o registro de comandos que paleta, atalhos e menus usarão:
abrir, fechar, navegar, trocar modo, ajustar regiões e sair, com validação de
argumentos, disponibilidade e histórico com inversos.

A Frente E acrescenta o modelo de documentos: duplicatas, abas fixadas e ordenadas,
recentes, e o contrato de leitura e salvamento com detecção de mudanças feitas por
outros programas. O editor ainda não lê o disco: o adaptador de arquivos chega com
os frontends.

A Frente F acrescenta as configurações: nove seções tipadas com chaves estáveis e
validação, resolvidas em camadas (padrão, usuário, workspace e CLI). Segurança e
logging só mudam pela configuração do usuário. A leitura de arquivos de
configuração chega com o `rats-config`.

A Frente G acrescenta a interface lógica que os frontends vão desenhar: painéis,
foco, grupos de editores, notificações, diálogos, barra de status, paleta de
comandos e explorador, com um contrato que diz o que mudou a cada atualização.

A Frente H fecha o plano independente com segurança e qualidade: códigos de erro
estáveis, logs sem dados sensíveis, caminhos não UTF-8 preservados, política de
acesso a arquivos e autorização explícita para processos e rede.

O plano de integração começa com a I.00, que organiza o repositório em três crates:
`rte-core` (núcleo, só com a biblioteca padrão), `rte-text` (motor de texto) e o
binário `rte`, que vai receber disco, logs e frontends.

A Frente J acrescenta o motor de texto `rte-text`: edição por grafemas, desfazer e
refazer, busca e substituição, e o fim de linha original preservado ao salvar. Ele
passou a ser o texto dos documentos na J.10.

A Frente I liga o editor ao sistema: lê e salva arquivos de verdade, lê a
configuração do usuário e do workspace, restaura a sessão e os recentes, e grava
logs. Detalhes em `docs/architecture/platform.md`.

A Frente K traz a tela no terminal, com abas, explorador, numeração de linhas e
barra de status conforme as regiões do modo, e edição de texto com desfazer e
salvar, paleta de comandos, realce de sintaxe, diálogos, mouse e área de
transferência. `cargo run -- --dev .` abre o repositório;
Ctrl+P busca arquivos, F1 busca comandos, Ctrl+S salva e Ctrl+Q sai.
Detalhes e atalhos em `docs/architecture/tui.md`.

## Compilar e consultar o CLI

Requer Rust 1.92 ou posterior. Linux é a plataforma prioritária.

```sh
cargo build --locked --jobs 5
cargo run --locked --jobs 5 -- --help
cargo run --locked --jobs 5 -- --version
```

- [Guia de utilização](docs/guide/usage.md)
- [Arquitetura da Fase A](docs/architecture/foundation.md)
- [Estado da aplicação](docs/architecture/application-state.md)
- [Modos de interface](docs/architecture/modes.md)
- [Comandos](docs/architecture/commands.md)
- [Documentos](docs/architecture/documents.md)
- [Organização em crates](docs/architecture/workspace.md)
- [Motor de texto](docs/architecture/text-engine.md)
- [Desenvolvimento e documentação](docs/development/contributing.md)
- [Referência e diagnóstico](docs/reference/cli.md)
- [Histórico de alterações](CHANGELOG.md)
