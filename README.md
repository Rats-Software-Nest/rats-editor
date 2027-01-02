# rats-editor

Editor nativo de texto e código do ecossistema rats. O executável é `rte`.

O editor abre no terminal ou numa janela própria, lê e salva arquivos de verdade e
tem oito modos de interface, do minimalista ao de desenvolvimento, que mudam os
painéis visíveis sem reiniciar.

## O que funciona hoje

- **Arquivos:** abrir, editar e salvar com gravação atômica e detecção de mudanças
  feitas por outros programas; arquivos que não são UTF-8 abrem somente leitura;
  BOM e fim de linha preservados; sessão e recentes restaurados ao abrir.
- **Edição:** motor próprio (`rte-text`) por grafemas, com desfazer e refazer,
  recuar, duplicar e mover linhas, área de transferência e mouse.
- **Interface:** abas, explorador, numeração de linhas, barra de status, paleta de
  comandos (Ctrl+P arquivos, F1 comandos, Ctrl+G linha), diálogos e realce de
  sintaxe.
- **Busca:** no arquivo (Ctrl+F, Ctrl+H) e no projeto (Ctrl+Shift+F ou Alt+F), com
  expressões regulares e substituição.
- **Servidores de linguagem (LSP):** diagnósticos, documentação (Alt+K), ir para a
  definição (F12), completar código (Ctrl+Espaço), renomear (F2) e símbolos na
  paleta (`@` e `#`), configuráveis na seção `[lsp]`. Cada servidor só inicia com
  a sua autorização.
- **Janela (`--gui`):** a mesma interface pelo `rats-wgpu`, com título do
  documento, cursor em bloco, teclas mortas e IME, área de transferência do sistema
  e fontes de reserva.
- **Configuração e logs:** `~/.config/rats/rats-editor/config.toml` e
  `.rats/editor.toml` no projeto; logs em JSON pelo `rats-logging`, sem caminhos nem
  conteúdo dos arquivos.

Ainda não existem quebra visual de linhas longas, ações de código do LSP, vários
cursores nem os mapas de teclas dos perfis vim, helix e emacs.

## Instalar e usar

Requer Rust 1.92 ou posterior. Linux é a plataforma prioritária.

```sh
cargo install --path . --locked --force --jobs 5   # atualiza ~/.cargo/bin/rte
rte --dev .                # terminal, modo Desenvolvimento, na pasta atual
rte --gui notas.md         # janela
scripts/install-desktop.sh # atalho e ícone no menu (opcional)
```

Mesclar na `develop` não atualiza o binário instalado: rode o `cargo install` de
novo. Ctrl+S salva e Ctrl+Q sai; os atalhos estão em
[`docs/architecture/tui.md`](docs/architecture/tui.md).

## Organização

O repositório tem três crates: `rte-core` (estado, modos, comandos, configuração e
segurança, só com a biblioteca padrão), `rte-text` (motor de texto) e o binário
`rte` (disco, logs, LSP, terminal e janela). O CI confere essas fronteiras com
`scripts/check-crates.sh`.

- [Guia de utilização](docs/guide/usage.md)
- [Referência do CLI](docs/reference/cli.md)
- [Modos de interface](docs/architecture/modes.md)
- [Terminal](docs/architecture/tui.md) e [janela](docs/architecture/gui.md)
- [Servidores de linguagem](docs/architecture/lsp.md)
- [Configuração](docs/architecture/configuration.md)
- [Plataforma: disco, sessão e logs](docs/architecture/platform.md)
- [Motor de texto](docs/architecture/text-engine.md)
- [Organização em crates](docs/architecture/workspace.md)
- [Desenvolvimento e documentação](docs/development/contributing.md)
- [Histórico de alterações](CHANGELOG.md)
