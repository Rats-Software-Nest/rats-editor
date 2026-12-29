# Configurações (Frente F)

A Frente F define as configurações do editor: seções tipadas com valores padrão,
chaves estáveis, validação, camadas com precedência e a política de logs. Tudo
acontece em memória. Ler e gravar arquivos será papel do `rats-config`. O editor
só decide as políticas: quais chaves existem, quem pode alterá-las e o que fazer
com valores inválidos.

## Seções

`Settings` reúne nove seções. Os padrões entre parênteses valem quando nenhuma
camada define a chave.

| Seção | Chaves | O que controla |
| --- | --- | --- |
| `startup` | `mode` (`minimal`), `frontend` (`tui`), `restore-session`, `welcome-screen` | Inicialização (F.2) |
| `modes` | `remember-layout`, `modes.<modo>.<região>` | Regiões preferidas de cada modo (F.3) |
| `frontend` | `tui.rounded-borders`, `tui.mouse`, `gui.corner-radius` (6) | Ajustes só de TUI ou só de GUI (F.4) |
| `profile` | `keymap` (`classic`), `custom-name`, `leader` (`space`) | Perfil de edição (F.5) |
| `appearance` | `theme` (`rats-original`), `font-family` (Monaspice Xe Nerd Font Mono), `font-size` (13), `line-height` (140%), `ligatures`, `density`, `animations`, `high-contrast`, `ui-scale` | Aparência (F.6) |
| `text` | `tab-width` (4), `indentation`, `line-numbers`, `word-wrap`, `auto-indent`, `auto-close-pairs`, `trim-trailing-whitespace`, `insert-final-newline`, `line-ending` (`lf`), `rulers` | Comportamento textual (F.7) |
| `saving` | `autosave` (`off`), `autosave-delay-ms`, `external-change` (`ask`), `recovery-snapshots`, `format-on-save` | Salvamento (F.8) |
| `security` | `external-processes` (`ask`), `follow-external-symlinks` (não), `large-file-limit-mib` (64) | Segurança (F.9) |
| `logging` | `level` (`info`), `directory`, `retention-days` (14), `max-file-mib` (10), `record-paths` (não) | Política de logs (F.10) |

`Settings::specs()` lista cada chave com tipo, intervalo, escopo, resumo e
opções aceitas. A paleta de comandos e a documentação futura usam essa lista.

O estilo da numeração (`text.line-numbers`) é separado de mostrar ou ocultar a
coluna. Mostrar ou ocultar é ajuste de região de cada modo, como em
`modes.dev.line-numbers`. Temas fora dos sete oficiais (`OFFICIAL_THEMES`) são
aceitos por identificador e serão resolvidos pelo `rats-theme`. Processos
externos não têm a opção "permitir sempre": a autorização é feita por operação.

## Valores e validação

Cada valor é um `Value`: booleano, inteiro, texto, caminho (que pode não ser
UTF-8) ou lista de inteiros. `Settings::set` confere o tipo, o intervalo, a lista
de opções e o formato antes de alterar a chave. Em caso de erro, nada muda.
Identificadores (tema, perfil personalizado, partes da tecla líder) usam `a-z`,
`0-9` e hífen, começando por letra. Réguas são ordenadas e repetições saem.
Texto vazio desfaz `profile.custom-name` e `logging.directory`, e esse
diretório precisa ser absoluto.

`Settings::validate` confere uma configuração inteira, inclusive uma montada
campo a campo, e devolve cada chave inválida com o motivo. Também confere
`modes.layout`: a região de avisos nunca é ocultada e cada modo e região aparece
uma vez. Com `profile.keymap = custom` e sem `profile.custom-name`, vale o perfil
personalizado padrão, como já acontece com `--keymap custom`.

As mensagens de `SettingError` nunca repetem o valor recusado, que pode conter
caminhos ou outros dados do usuário.

## Camadas

`resolve` aplica camadas (`Layer`) sobre os padrões, nesta ordem de precedência,
qualquer que seja a ordem recebida:

1. `Default`: padrões do editor;
2. `User`: configuração do usuário;
3. `Workspace`: configuração do workspace aberto;
4. `Launch`: seleções explícitas do CLI (`Layer::from_launch`).

Um valor inválido não impede a inicialização: ele entra em `issues` com a
origem, e a chave mantém o valor da camada anterior. Chaves de segurança e de
logging têm escopo `User`, porque um workspace não confiável não deve liberar
processos nem desviar ou ampliar logs. Um workspace que tenta alterá-las é
ignorado da mesma forma. `Resolution::origin` informa a camada que definiu cada
valor efetivo.

## Inicialização

`Application::configured` recebe a configuração resolvida. O CLI continua
vencendo modo, frontend e perfil (`Preferences::resolve`), e as regiões de
`modes.layout` são aplicadas ao estado inicial. Quando houver snapshot, os
ajustes da sessão serão aplicados depois dos da configuração, se
`modes.remember-layout` estiver ligado. `Application::new` e `with_session`
continuam aceitando apenas `Preferences`.

Por enquanto o executável usa `Settings::default()`. A leitura dos arquivos do
usuário e do workspace chega com a integração do `rats-config`.

## Logging

`LoggingPolicy::configure` combina `LoggingSettings` com `XDG_STATE_HOME` e
`HOME`. Um `logging.directory` absoluto substitui o destino padrão
`$XDG_STATE_HOME/rats/rats-editor/logs` (ou `~/.local/state/...`). A política
leva nível, retenção, tamanho máximo e `record_paths` ao futuro coletor do
`rats-logging`, que cuida de abrir, rotacionar e escrever. Nada é criado em disco
nesta etapa.

## Servidores de linguagem

A seção `[lsp]` dos mesmos arquivos configura os servidores de linguagem e
não passa pelo registro de chaves: veja [Servidores de linguagem](lsp.md). O
workspace só liga e desliga servidores.
