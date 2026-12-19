# Modos de interface (Frente C)

O módulo `modes` registra os oito modos aprovados e decide, para cada um, quais
ferramentas estão disponíveis e quais regiões aparecem por padrão. A troca de modo
acontece no estado central, sem reiniciar o editor e sem perder contexto.

## Registro e aliases

`Mode::ALL` lista os oito modos na ordem de apresentação. `Mode::info()` devolve o
identificador estável, o nome, a finalidade e os argumentos longo e curto. O parser
do CLI usa `Mode::from_flag`, que consulta o registro, e `Mode::from_id` converte o
identificador persistido.

| Modo | ID | Longo | Curto |
| --- | --- | --- | --- |
| Minimalista | `minimal` | `--minimal` | `-m` |
| Foco | `focus` | `--focus` | `-f` |
| Desenvolvimento | `dev` | `--dev` | `-d` |
| Escrita | `write` | `--write` | `-w` |
| Revisão | `review` | `--review` | `-r` |
| Worktree | `worktree` | `--worktree` | `-t` |
| Depuração | `debug` | `--debug` | `-b` |
| Assistido | `assist` | `--assist` | `-a` |

## Capacidades

`Mode::capabilities()` devolve as ferramentas lógicas que o modo disponibiliza.
Paleta de comandos e busca existem em todos os modos, para que as ferramentas
possam ser acionadas sob demanda. Uma capacidade não inicia serviço, não garante
que algo apareça na tela e não autoriza ferramentas externas ou agentes.

Distribuição inicial, proposta nesta frente e aberta a revisão:

| Modo | Além de paleta e busca |
| --- | --- |
| Minimalista | nada |
| Foco | explorador |
| Desenvolvimento | explorador, estrutura, diagnósticos, terminal, tarefas, Git, diff |
| Escrita | explorador, estrutura, prévia Markdown, ferramentas de escrita |
| Revisão | explorador, diagnósticos, Git, diff, pull requests |
| Worktree | explorador, terminal, tarefas, Git, diff, worktrees, pull requests |
| Depuração | explorador, diagnósticos, terminal, tarefas, depurador |
| Assistido | explorador, diagnósticos, diff, assistente |

## Visibilidade lógica

`Region` nomeia as regiões lógicas: avisos, abas, barra de status, numeração de
linhas, breadcrumbs, barra de atividades, painel lateral, painel de ferramentas e
painel inferior. A disposição visual pertence ao frontend e ao `rats-layout`.

| Modo | Regiões visíveis por padrão, além dos avisos |
| --- | --- |
| Minimalista | nenhuma |
| Foco | status, numeração |
| Desenvolvimento | todas |
| Escrita | abas, status, painel lateral |
| Revisão | abas, status, numeração, painel lateral, painel de ferramentas |
| Worktree | abas, status, numeração, atividades, painel lateral, painel inferior |
| Depuração | abas, status, numeração, painel lateral, painel de ferramentas, painel inferior |
| Assistido | abas, status, numeração, painel lateral, painel de ferramentas |

A região de avisos (`Notices`) concentra alterações não salvas, tarefas em execução e
erros. Ela aparece em todos os modos, e tentar ocultá-la devolve
`StateError::RegionLocked`, conforme a filosofia de modos: nenhum modo esconde
informação crítica.

## Estado inicial

Hoje o editor não carrega snapshot salvo, então o modo inicial é o do CLI ou o
padrão minimalista. `EditorState::restore` já aplica a precedência completa
(argumento do CLI, depois snapshot, depois minimalista) quando recebe o modo do CLI
ainda sem resolver; a integração com `rats-config` deve chamá-lo assim. Cada modo
começa com sua visibilidade padrão e sem ajustes.

`Application.preferences.mode` guarda o modo de lançamento e não muda com as trocas.
O modo corrente é sempre `Application.state.mode()`.

## Alternância e preservação de contexto

`EditorState::switch_mode` troca o modo em `Starting` ou `Running` e devolve um
`ModeSwitch` com as capacidades ganhas e perdidas, para o frontend reagir. Trocar
para o modo corrente não muda nada. Documentos, documento ativo, revisões,
carregamentos e confirmação pendente ficam intactos.

`set_region_visible` mostra ou oculta uma região no modo corrente. O ajuste é
guardado por modo, então quem oculta o painel inferior no desenvolvimento e passa
pelo minimalista reencontra o painel oculto ao voltar. Ajustar uma região para o
valor padrão remove o ajuste. `reset_layout` descarta os ajustes do modo corrente.

## Independência de frontend e de perfil

`modes` não depende de `Presentation` nem de `Keymap`. Capacidades e visibilidade
são as mesmas em TUI e GUI; cada frontend adapta a apresentação às suas
possibilidades. A troca de modo não altera frontend nem perfil de edição.

## Contrato de restauração

`SessionSnapshot` guarda o modo e a lista de `LayoutOverride` (modo, região,
visível). Ao restaurar, um modo explícito no lançamento prevalece sobre o salvo, mas
os ajustes de todos os modos são reaplicados. Ajustes que ocultariam a região de
avisos são ignorados. Para gravar em disco, a integração com `rats-config` deve usar
os identificadores estáveis `Mode::info().id` e `Region::id()` e ignorar valores
desconhecidos.

## Limites desta frente

- Presets personalizados de modo ficam para a frente de configurações.
- Atalhos por modo dependem do `rats-input`.
- Carregamento e encerramento de serviços ao ganhar ou perder capacidades ficam com
  cada ferramenta, quando existir.
