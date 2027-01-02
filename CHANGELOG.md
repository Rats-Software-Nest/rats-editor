# Changelog

## Em desenvolvimento — 0.1.0-alpha.1

- I.00: workspace com os crates `rte-core` (núcleo só com a biblioteca padrão),
  `rte-text` (motor de texto, ainda vazio) e `rats-editor` (binário `rte`). Identificação e
  caminhos lexicais em módulos de base, erros definidos em cada módulo e `AppError` no
  executável, sem ciclos entre módulos. O CI confere as fronteiras com
  `scripts/check-crates.sh`. A biblioteca passou de `rats_editor` para `rte_core`.
- Frente J: motor de texto `rte-text` com buffer sobre a `ropey` atrás do trait
  `TextStorage`, fronteiras de grafema, largura de exibição com tabulação, posições,
  cursor e seleção com coluna lembrada, inserir, apagar, nova linha com recuo,
  recuar, duplicar e mover linhas, desfazer e refazer com agrupamento e marca de
  texto salvo, busca e substituição literal, fim de linha preservado e ajustes ao
  salvar. Testes de propriedade e medições com arquivos de 1 MB e 50 MB.
- Frente I: biblioteca `rats_editor` com o módulo `platform`. Leitura e salvamento
  atômico em disco com detecção de conflito, permissões e links preservados;
  arquivos que não são UTF-8 abrem somente leitura; verificação de alterações
  externas ao focar e a cada 2 s; raiz do workspace e listagem para o explorador;
  configuração do usuário e do workspace em TOML pelo `rats-config`; sessão e
  recentes no diretório de estado; logs em arquivo pelo `rats-logging`. O ID de
  sessão nos logs passou a ser só hexadecimal.
- J.10: texto dos documentos com `rats_editor::documents::Texts`. Edições,
  desfazer e refazer mantêm a revisão do estado em acordo com o histórico do motor;
  salvar aplica os ajustes de salvamento e preserva BOM e fim de linha; manter a
  versão do editor depois de uma mudança externa esquece o ponto salvo
  (`TextEditor::forget_saved`); documentos somente leitura recusam edições.
- Frente K (parte 1): primeira tela no terminal com `rats-runtime`,
  `rats-terminal` e `rats-widgets`. Visualizador somente leitura com abas,
  explorador lido sob demanda, numeração de linhas, barra de status, troca de
  modo e de documento, movimento do cursor e seleção, confirmação de
  alterações não salvas na linha de avisos e sessão gravada ao sair.
  `Application::start_with` permite ao executável decidir o frontend.
- Frente K (parte 2): edição no terminal. Digitar (com maiúsculas refeitas a
  partir do Shift), apagar, nova linha com recuo, recuar, desfazer e refazer,
  selecionar tudo, duplicar e mover linhas, salvar com Ctrl+S, "Salvar como"
  na linha de avisos para documentos sem nome, novo documento, e recarregar ou
  manter a versão do editor depois de uma mudança externa.
- Frente K (parte 3): paleta de comandos no terminal. Ctrl+P busca arquivos
  abertos, recentes e do workspace; F1 (ou Ctrl+Shift+P) busca comandos;
  Ctrl+G vai para uma linha. O `rte-core` ganhou `ProjectFiles` e
  `Palette::results_with`/`accept_with` para a busca de arquivos do projeto.
- Frente M, parte 3: a janela desenha o cursor de texto como um bloco com as
  cores trocadas (antes, ele não aparecia). README, guia de uso, índice e
  referência do CLI descrevem o estado atual.
- Frente N, parte 5: configuração por servidor na seção `[lsp]`: programa
  (nome do `PATH` ou caminho absoluto), argumentos, extensões, `settings`
  (respostas a `workspace/configuration` e `didChangeConfiguration`) e
  `initialization-options`; desligar servidores e acrescentar novos. O
  workspace só desliga servidores; valores inválidos são registrados e
  ignorados.
- Frente N, parte 4: renomear com F2 em todos os arquivos (sem gravar, com
  desfazer por documento) e símbolos do documento (`@`) e do projeto (`#`) na
  paleta.
- Frente N, parte 3: completar código com Ctrl+Espaço e os gatilhos do
  servidor, lista filtrada ao digitar, Enter/Tab aceitam e trocas extras
  (como `use`) entram no mesmo Ctrl+Z.
- Frente N, parte 2: hover (Alt+K) numa caixa perto do cursor, ir para a
  definição (F12, abrindo o arquivo) e voltar (Alt+B).
- Frente N, parte 1: cliente LSP (JSON-RPC próprio sobre `serde_json`) para
  rust-analyzer, pyright, typescript-language-server, gopls e clangd, iniciado
  com autorização a cada execução nos modos com diagnósticos; documentos
  sincronizados (abrir, mudar, salvar, fechar), colunas em UTF-8 ou UTF-16, e
  diagnósticos sublinhados, contados na barra de status, mostrados sob o cursor
  e percorridos com F8/Shift+F8.
- Frente M, parte 2: título da janela com o documento ativo e o estado,
  fontes de reserva pelo fontconfig (ideogramas e símbolos), atalho
  `.desktop`, ícone e `scripts/install-desktop.sh`.
- Frente M, parte 1: `rte --gui` abre a mesma interface numa janela pelo
  `rats-wgpu` (texto digitado com Caps Lock, acentos e IME, área de
  transferência do sistema); fonte da configuração ou de `RTE_FONT`; teste em
  tela virtual no CI (`scripts/open-window.sh`).
- L.4: substituir no projeto: Ctrl+H no painel Busca, Alt+X tira arquivos,
  Alt+A pede confirmação; arquivos fechados gravados de forma atômica com a
  checagem de conflito (os que mudaram depois da busca ficam de fora), abertos
  recebem a troca no texto com desfazer.
- L.3: busca no projeto com Ctrl+Shift+F (ou Alt+F): painel Busca na região
  lateral, varredura em thread com o crate `ignore` (respeita `.gitignore`, sem
  seguir links, sem binários), resultados aos poucos por arquivo, cancelamento
  com Esc, limites de arquivos e de resultados, e Enter ou clique abre o arquivo
  no resultado.
- L.2: substituir no arquivo com Ctrl+H (Enter substitui e vai ao próximo, Alt+A
  todos num passo de desfazer) e expressões regulares com Alt+R pelo crate
  `regex` no `rte-text` (`Pattern`, grupos `$1` na substituição, erro na barra).
  Documentos somente leitura só buscam.
- L.1: busca no arquivo com Ctrl+F: barra incremental, F3 e Shift+F3, contagem
  "3 de 12" com prazo por desenho, maiúsculas (Alt+C) e palavra inteira (Alt+W),
  destaque das ocorrências visíveis e Esc mantendo a seleção.
- Texto digitado pelo `Event::Text` do `rats-terminal` v0.2.0: Caps Lock,
  acentos compostos e IME entram com a caixa original, sem duplicar a tecla.
  A cópia para o sistema passa pelo pedido de clipboard do host.
- Frente K (parte 6): mouse e área de transferência. Clicar posiciona o
  cursor, arrastar e Shift+clique selecionam, abas, explorador e botões dos
  diálogos respondem ao clique. Ctrl+C, Ctrl+X e Ctrl+V com registro do editor
  e OSC 52; colar do terminal chega inteiro, num passo de desfazer.
- Frente K (parte 5): diálogos no terminal. Confirmações destrutivas, "Salvar
  como", substituição de arquivo e conflito ao salvar viram caixas no meio da
  tela, com botões escolhidos por Tab e setas, "Cancelar" como padrão nos
  descartes e Esc para cancelar.
- Frente K (parte 4): realce de sintaxe com as gramáticas padrão do
  `syntect` e as cores do `[syntax]` do `rats-theme`, em
  `rats_editor::highlight`. Estado guardado a cada 128 linhas e na tela,
  prazo por desenho e por tique, e a linguagem na barra de status. O
  `rte-text` ganhou `Buffer::first_change_since`.
- Fundação de `rte` em Rust Edition 2024, com Rust mínimo 1.92.
- Seleção independente de modo de interface, frontend e perfil de edição.
- Validação de argumentos, caminhos nativos, ajuda, versão e erros tipados.
- Resolução do destino de logs, testes do executável e validação automatizada de Rustdoc e Sphinx.
- Frente B: identificação da aplicação, ciclo de vida, IDs de sessão e documentos, documentos
  abertos e ativo, alterações não salvas por revisão, pedidos de fechamento e encerramento com
  confirmação destrutiva protegida contra diálogos desatualizados, carregamento com falha e nova
  tentativa, e snapshot do estado persistente.
- Frente C: registro dos oito modos com IDs estáveis, capacidades e regiões visíveis por modo,
  troca de modo sem perder documentos nem confirmações, ajustes de visibilidade guardados por
  modo e restaurados pelo snapshot, e região de avisos críticos que nenhum modo oculta.
- Frente D: registro de comandos com IDs estáveis, metadados alinhados ao rats-actions,
  argumentos tipados, disponibilidade com motivo, execução validada, navegação entre documentos,
  comandos de modo e layout, fechamento e saída com confirmação, e histórico com inversos.
- Frente E: caminhos normalizados e duplicatas, documentos sem nome numerados, metadados, recentes
  e ordem de ativação, abas com títulos distintos, fixação e ordenação, fechar outros e todos,
  contrato de leitura e salvamento com armazenamento simulado e detecção de mudanças externas.
- Frente F: configurações tipadas em nove seções (inicialização, modos, frontend, perfil,
  aparência, texto, salvamento, segurança e logging), chaves estáveis com validação,
  camadas padrão, usuário, workspace e lançamento resolvidas em memória, segurança e logging
  restritos ao usuário, e política de logs com nível, retenção e proteção de caminhos.
- Frente G: interface lógica com doze painéis em três áreas, visibilidade por modo e
  capacidade, foco com prioridade para diálogos e paleta, grupos de editores com divisão e
  movimentação, notificações com limite, diálogos de confirmação com cancelar como padrão,
  barra de status, paleta com prefixos e busca aproximada, explorador sem acesso a disco e
  contrato de atualização por partes.
- Frente H: códigos estáveis para todos os erros, diagnósticos com redação de caminhos e
  valores sensíveis, contrato com o rats-logging, validação e exibição sem perdas de caminhos
  (inclusive não UTF-8), política de acesso a arquivos (links externos e arquivos grandes),
  autorização por operação para processos e rede, testes de segurança e de integração de ponta
  a ponta, e revisão arquitetural.
