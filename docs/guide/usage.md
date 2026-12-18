# Guia de utilização

Use `rte --help` para consultar os modos e `rte --version` para identificar
a compilação. Para instalar o binário a partir do código, use Rust 1.92 ou posterior
e execute, na raiz do repositório:

```sh
cargo install --path . --locked --jobs 5
```

O lançamento sem opções seleciona modo minimalista, frontend de terminal e perfil
clássico. Um caminho opcional identifica o arquivo ou diretório solicitado.
O bootstrap guarda a seleção e retorna um diagnóstico de indisponibilidade
do frontend. Por exemplo, `rte -m --gui arquivo.txt` seleciona o modo minimalista,
a janela e o caminho `arquivo.txt`.

Use `--` antes de um caminho que começa com hífen, como em
`rte -- -rascunho.txt`. Caminhos são mantidos no formato nativo do sistema.
Consulte a [referência do CLI](../reference/cli.md) para os códigos de saída.
