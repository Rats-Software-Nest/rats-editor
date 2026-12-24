# Interface lógica (Frente G)

A Frente G define o que os frontends TUI e GUI apresentam, sem desenhar nada.
O módulo `ui` guarda o estado que só a interface tem: painéis escolhidos, foco,
grupos de editores, notificações, mensagens, paleta e explorador. O resto vem
do `EditorState`: abas, status e confirmações. Os frontends só traduzem esse
modelo para a tela e devolvem eventos.

## Painéis

`PanelId` registra doze painéis com IDs estáveis. Cada painel tem nome, área
padrão (`Dock`) e a capacidade de modo que exige:

| Área | Painéis |
| --- | --- |
| Lateral (`side-panel`) | Explorador, Busca, Controle de versão, Worktrees |
| Ferramentas (`tool-panel`) | Estrutura, Prévia, Assistente, Pull requests |
| Inferior (`bottom-panel`) | Terminal, Tarefas, Diagnósticos, Depuração |

O editor central não é painel e está sempre presente.

Cada área mostra um painel por vez. Um painel está visível quando três coisas
valem ao mesmo tempo: a região da área está visível no modo corrente, o modo
oferece a capacidade do painel e o painel é o escolhido da área. A escolha fica
guardada mesmo num modo que não oferece o painel. Nesse caso a área mostra o
primeiro painel disponível, e a escolha volta a valer quando o modo voltar.

`show_panel` escolhe o painel, torna a região visível no modo corrente (o ajuste
fica guardado por modo, como na Frente C) e passa o foco a ele. `hide_dock` e
`toggle_panel` ocultam a área.

## Foco

O foco efetivo segue esta prioridade: diálogo, paleta e, por último, o foco
escolhido (editor ou um painel). Um painel só recebe foco se estiver visível.
Se ele deixar de estar visível, por exemplo numa troca de modo, o foco volta ao
editor na próxima observação. `active_panel` informa o painel com foco.

## Grupos e abas

`EditorGroups` mantém pelo menos um grupo. Um documento pode aparecer em mais de
um grupo, como duas vistas do mesmo arquivo. As abas de um grupo seguem a ordem
global do estado, com as fixadas primeiro, e marcam o documento ativo daquele
grupo.

- Dividir cria um grupo depois do ativo, com uma vista do documento ativo.
- Mover leva um documento de um grupo para outro. Se a origem ficar vazia, ela é
  removida.
- Fechar um grupo passa ao vizinho os documentos que só ele exibia. O último grupo
  não pode ser fechado.

Na sincronização, documentos fechados saem dos grupos e a aba vizinha assume
onde eles eram ativos. Um grupo esvaziado por isso é removido. Documentos novos
entram no grupo ativo. Um grupo recém-criado e vazio continua existindo. Se o
documento ativo do estado só aparece em outro grupo, esse grupo se torna o ativo.
Focar um grupo ativa no estado central o documento ativo desse grupo.

## Notificações

`Notifications` guarda até 50 notificações com gravidade (informação, aviso e
erro). Erros são persistentes. Ao passar do limite, sai primeiro a mais antiga
de menor gravidade, para que avisos não empurrem um erro para fora.
`notify_settings_issues` transforma os problemas da configuração (Frente F) em
avisos que citam a chave, a origem e o motivo, nunca o valor recusado.

## Diálogos

A confirmação pendente no estado central sempre vira o diálogo da frente, com
título, documentos afetados e botões "… sem salvar" e "Cancelar". O botão padrão
é sempre o que cancela. A resposta continua indo para `EditorState::confirm` com
o token da confirmação. Mensagens informativas ficam numa fila atrás da
confirmação e são fechadas com `acknowledge_message`.

## Status

`status_items` monta a barra a partir do estado. Cada item tem ID estável e
lado, para que a barra possa ser configurada no futuro. Os itens são: modo,
documento ativo (com `●` quando modificado), situação do documento (carregando,
falha, apagado ou alterado fora do editor, somente leitura), quantidade não
salva, contagem de erros e avisos, e perfil de edição. Itens sem conteúdo não
aparecem.

## Paleta de comandos

O prefixo da consulta define o tipo, como no catálogo funcional:

| Prefixo | Tipo | Situação |
| --- | --- | --- |
| nenhum | Arquivos abertos e recentes | Disponível |
| `>` | Comandos | Disponível, só os executáveis agora |
| `:` | Ir para linha (`12` ou `12:4`) | Disponível com documento ativo |
| `?` | Ajuda da paleta | Disponível |
| `@` | Símbolos do documento | Aguarda `rats-lsp` |
| `#` | Símbolos do projeto | Aguarda `rats-lsp` |
| `/` | Conteúdo | Aguarda a busca |

A busca é aproximada: os caracteres da consulta precisam aparecer em ordem, sem
diferenciar maiúsculas. Caracteres seguidos e inícios de palavra pontuam mais, e
empates mantêm a ordem original. Aceitar um item devolve uma `PaletteAction`,
que o frontend executa. Um comando com argumentos obrigatórios deve ter os
argumentos pedidos antes da execução.

## Explorador

`Explorer` monta a árvore a partir de entradas relativas à raiz, fornecidas por
quem lê o disco. Ele próprio não acessa o sistema de arquivos. Caminhos absolutos
ou com `..` são ignorados. Diretórios vêm antes de arquivos e os nomes são
ordenados sem diferenciar maiúsculas. Entradas ocultas (com `.`) ficam de fora
até `set_show_hidden(true)`. As linhas marcam arquivos abertos e modificados.
`reveal` expande os diretórios até um caminho e o seleciona. Atualizar as
entradas preserva expansões e seleção que ainda existem.

## Modelo de documentos

`Interface::documents` combina as abas com os grupos: cada `DocumentView` traz
título, caminho, situação e os grupos que exibem o documento.

## Contrato de atualização

1. O frontend aplica eventos e comandos ao `EditorState` e à `Interface`.
2. Chama `Interface::observe(&state)`. A interface compara o estado com a última
   observação, sincroniza os grupos, corrige o foco e registra as partes
   afetadas.
3. Chama `take_changes()` e redesenha só as partes devolvidas (`Part`): layout,
   foco, abas, documentos, notificações, diálogo, status, paleta e explorador.

Remover um grupo ou trocar o grupo ativo marca layout e foco. Com a paleta
aberta, qualquer mudança no estado central marca a paleta, porque arquivos e
comandos disponíveis dependem dele. Na primeira consulta todas as partes estão
marcadas. Operações da própria
interface, como notificar ou abrir a paleta, marcam suas partes na hora.
