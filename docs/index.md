# rats-editor

`rte` é o editor nativo de texto e código do ecossistema rats. Ele abre no terminal
ou numa janela própria, lê e salva arquivos, tem oito modos de interface, paleta de
comandos, realce de sintaxe, busca no arquivo e no projeto e servidores de
linguagem (LSP) iniciados só com autorização. O [README](https://github.com/Rats-Software-Nest/rats-editor#readme)
lista o que funciona hoje.

```{toctree}
:maxdepth: 2

guide/usage
reference/cli
architecture/foundation
architecture/application-state
architecture/modes
architecture/commands
architecture/documents
architecture/configuration
architecture/interface
architecture/security
architecture/review
architecture/workspace
architecture/text-engine
architecture/platform
architecture/tui
architecture/gui
architecture/lsp
development/contributing
changelog
fundacao-rust
```

<a href="rustdoc/rte_core/index.html">Abrir a referência do núcleo (<code>rte_core</code>) em Rustdoc</a> ·
<a href="rustdoc/rte_text/index.html">motor de texto (<code>rte_text</code>)</a>
