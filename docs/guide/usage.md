# Guia de utilização

Use `rte --help` para consultar os modos e `rte --version` para identificar
a compilação. Para instalar o binário a partir do código, use Rust 1.92 ou posterior
e execute, na raiz do repositório:

```sh
cargo install --path . --locked --force --jobs 5
```

O binário vai para `~/.cargo/bin/rte`. Ele não se atualiza sozinho: depois de
atualizar o repositório, rode o mesmo comando de novo.

O lançamento sem opções abre o terminal no modo minimalista, com o perfil
clássico. Um caminho opcional abre um arquivo; um diretório vira o projeto (a raiz
do explorador, da busca e dos servidores de linguagem). Por exemplo,
`rte -m --gui arquivo.txt` abre `arquivo.txt` numa janela, no modo minimalista.
A janela precisa de uma sessão gráfica (`WAYLAND_DISPLAY` ou `DISPLAY`).

Use `--` antes de um caminho que começa com hífen, como em
`rte -- -rascunho.txt`. Caminhos são mantidos no formato nativo do sistema.
Consulte a [referência do CLI](../reference/cli.md) para os códigos de saída.
