# Integração com o sistema (Frente I)

O núcleo `rte-core` continua só com a biblioteca padrão. Tudo o que toca o disco
ou usa bibliotecas externas fica na biblioteca `rats_editor`, no módulo
`platform`, dentro do pacote do executável `rte`. Ela depende de
`rats-config` 0.1.1, `rats-logging` 0.1.0 (com o recurso `panic-hook`), `toml`
e `tracing`.

## Arquivos

| Arquivo | Onde | Conteúdo |
| --- | --- | --- |
| Configuração comum | `~/.config/rats/config.toml` | Chaves de todos os apps rats; o editor usa as que conhece. Lida à parte: um erro nela não descarta a do editor |
| Configuração do usuário | `~/.config/rats/rats-editor/config.toml` | Camada `User` |
| Configuração do workspace | `<raiz>/.rats/editor.toml` | Camada `Workspace`, sem segurança nem logging |
| Sessão | `~/.local/state/rats/rats-editor/session.toml` | Modo, documentos, ativo, fixadas e regiões |
| Recentes | `~/.local/state/rats/rats-editor/recent.toml` | Até 20 caminhos absolutos |
| Logs | `~/.local/state/rats/rats-editor/logs/rte.log` | JSON por linha, rotação diária e por tamanho |

Os diretórios vêm de `rats_config::app_dirs("rats-editor")`. Configuração, sessão
e recentes são TOML. Tabelas aninhadas viram chaves pontuadas:
`[text] tab-width = 2` é `text.tab-width`, e `[modes.dev] side-panel = false` é o
ajuste de região do modo dev.

## Leitura e salvamento (`FsStore`)

`FsStore` implementa o contrato `DocumentStore` da Frente E.

- A marca de versão é a data de modificação em nanossegundos mais o tamanho.
- Salvar compara a marca com a esperada antes de gravar. Se o arquivo mudou ou
  sumiu, devolve conflito sem gravar.
- A gravação é atômica: temporário no mesmo diretório, `sync`, renomeação por
  cima do destino e `sync` do diretório. As permissões do arquivo original são
  mantidas. Num link simbólico, o conteúdo vai para o alvo e o link continua.
- Quando trocar o arquivo mudaria algo além do conteúdo, a gravação é feita no
  próprio arquivo, sem a troca atômica: se ele tem outros links físicos, se
  pertence a outro dono ou grupo, ou se o diretório não permite criar o
  temporário.
- Um arquivo sem nenhuma permissão de escrita abre somente leitura. A
  verificação só lê metadados, para não disparar observadores de arquivos. Se o
  usuário mesmo assim não puder gravar, o salvamento falha sem perder o conteúdo.

## Codificação

O editor edita UTF-8, com ou sem BOM (a BOM é removida do texto e recolocada ao
salvar). Um arquivo com bytes que não são UTF-8 abre somente leitura: os bytes
inválidos aparecem como `U+FFFD` e salvar é recusado, para não corromper o
arquivo. Converter outras codificações fica para uma etapa própria.

## Alterações externas

`ExternalChecks` compara as marcas dos arquivos abertos quando a janela ganha foco
(`check`) e a cada 2 segundos enquanto o editor está em uso (`tick`). Só lê
metadados. Um observador do sistema de arquivos virá depois, reaproveitando o do
rats-local-search.

## Workspace e explorador

A raiz é o primeiro diretório, subindo a partir do caminho pedido (que pode ainda
não existir), que contém `.rats` ou `.git`. Ela guarda o prefixo que o usuário
usou, sem resolver links, para a política de acesso reconhecer links que saem do
projeto. Um diretório aberto sem marcador é a própria raiz; um arquivo
solto não tem workspace. Sem caminho no CLI, não há workspace.

`workspace::list` percorre a árvore em largura para o explorador, com no máximo
20 000 entradas e 32 níveis. `.git` nunca é listado. Links simbólicos aparecem
com o tipo do alvo, mas diretórios alcançados por link não são percorridos.

## Inicialização

1. Resolve a configuração: padrões, usuário, workspace e CLI.
2. Liga os logs. Se falhar, avisa no terminal e segue sem logs.
3. Registra os valores ignorados, com chave e código, sem o valor.
4. Restaura a sessão e os recentes, se `startup.restore-session` estiver ligado.
   O modo do CLI vence o da sessão, que vence o da configuração. As regiões da
   sessão valem sobre as da configuração, a menos que `modes.remember-layout`
   esteja desligado.
5. Abre o arquivo do CLI por último, como ativo.
6. Carrega os documentos passando pela política de acesso. Um arquivo grande ou
   alcançado por link para fora do projeto fica aguardando a decisão do frontend.
7. Inicializa o frontend. A sessão só é gravada num encerramento normal.

## Logs

O `LogContract` da Frente H vira a configuração do `rats-logging`: arquivo
`rte.log` com rotação diária e por tamanho, retenção por idade, ID da sessão e os
campos de caminho omitidos quando `logging.record-paths` está desligado. A escrita
roda numa thread própria com fila de 4096 registros; com a fila cheia, o registro
novo é descartado e contado. O diretório é criado só para o usuário (`0700`),
como a biblioteca exige. A variável `RTE_LOG` aceita diretivas de filtro para
depuração, como `RTE_LOG=debug`.
