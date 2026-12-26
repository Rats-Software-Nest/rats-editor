# Referência do CLI

```text
rte [OPÇÕES] [CAMINHO]
```

| Modo de interface | Longo | Curto |
| --- | --- | --- |
| Minimalista | `--minimal` | `-m` |
| Foco | `--focus` | `-f` |
| Desenvolvimento | `--dev` | `-d` |
| Escrita | `--write` | `-w` |
| Revisão | `--review` | `-r` |
| Worktree | `--worktree` | `-t` |
| Depuração | `--debug` | `-b` |
| Assistido | `--assist` | `-a` |

Selecione o frontend com `--tui` ou `--gui`. Para selecionar o perfil de edição,
use `--keymap PERFIL` ou `--keymap=PERFIL`. Os valores aceitos são `classic`,
`vim`, `helix`, `emacs` e `custom`. A seleção de perfil prepara o estado
inicial. Os atalhos dos perfis dependem da implementação de entrada e dos frontends.

Cada dimensão aceita uma única seleção. As opções são aceitas antes ou depois do
caminho, até o separador `--`. Quando o parser encontra `-h`/`--help` ou
`-V`/`--version`, ele encerra o processamento e escreve a informação em
`stdout`.

| Código | Resultado |
| --- | --- |
| `0` | Ajuda ou versão emitida. |
| `1` | Falha de configuração, inicialização ou saída. Nesta fase, TUI e GUI retornam indisponibilidade. |
| `2` | Opção desconhecida, conflito, valor ausente ou inválido, ou caminho excedente. |

## Diagnóstico e destino de logs

O CLI envia falhas a `stderr`. Nas opções desconhecidas, informa a posição do
argumento. As mensagens públicas omitem o valor recebido, o caminho e a causa de
E/S detalhada. A API Rust mantém a causa encadeada para tratamento pelo chamador.

O editor resolve o destino dos logs a partir de uma base absoluta
`$XDG_STATE_HOME`, com fallback em `$HOME/.local/state`. O destino é
`<base>/rats/rats-editor/logs/`. Se nenhuma base absoluta existir, o lançamento
termina com erro de configuração. Ajuda e versão dispensam essa resolução.
A Fase A resolve o caminho em memória. A coleta de eventos e a criação de arquivos
dependem da integração futura com `rats-logging`.

## API Rust

<ul>
<li><a href="../rustdoc/rte_core/index.html">Núcleo <code>rte_core</code></a></li>
<li><a href="../rustdoc/rte_text/index.html">Motor de texto <code>rte_text</code></a></li>
<li><a href="../rustdoc/rte/index.html">Binário <code>rte</code></a></li>
</ul>
