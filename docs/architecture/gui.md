# Janela (Frente M)

`rte --gui` abre o editor numa janela. É a mesma interface da TUI: o
`Viewer` desenha num buffer do Ratatui, e o `rats-wgpu` (revisão `84e28c4`,
a mesma do `rats-term`) mostra esse buffer numa janela com wgpu. Atalhos,
modos, painéis, diálogos, busca e mouse são os mesmos.

O que a janela muda:

- o texto digitado chega como `Event::Text`, com Caps Lock, acentos
  compostos e IME, sem depender do terminal;
- copiar vai direto para a área de transferência do sistema (o host da
  janela atende o pedido do editor, sem o limite do OSC 52), e Ctrl+V cola
  o que estiver nela, inclusive o que veio de outro programa;
- fechar a janela vale como Ctrl+Q: pergunta sobre alterações não salvas e
  grava a sessão;
- a janela manda o texto de Alt+letra (para o AltGr funcionar); quando a
  letra é a mesma da tecla, ela não é digitada, então Alt+F abre a busca no
  projeto sem escrever um "f";
- o `rats-wgpu` não desenha o cursor do terminal, então a célula do cursor
  ganha as cores trocadas (`Modifier::REVERSED`): um bloco fixo, sem piscar;
- cores em 24 bits sempre.

## Fonte e tamanho

A fonte vem de `appearance.font-family`, procurada entre as instaladas,
depois pelos nomes da fonte oficial (Monaspice Xe Nerd Font Mono), depois a
monoespaçada padrão do fontconfig (`fc-match monospace`), depois monoespaçadas
comuns (DejaVu Sans Mono, Liberation Mono...) e, por último, qualquer uma
que o `fontdb` marque como monoespaçada (essa busca pode cair numa fonte de
símbolos, por isso fica no fim). A variável `RTE_FONT` aponta um
arquivo `.ttf` ou `.otf` e tem precedência (sem negrito nem itálico).

A altura da linha, em pixels lógicos, é `font-size` (pontos a 96 ppp) vezes
`line-height` e `ui-scale`, entre 8 e 96. Com os padrões (13 pt, 140 %,
100 %) dá 24.

## Fontes de reserva

Caracteres que a fonte principal não tem (ideogramas, símbolos, emoji em
contorno) vêm de fontes de reserva, na ordem de `fc-match --sort monospace`.
Só entram as que a janela desenha: a primeira fonte de cada arquivo, em
TrueType ou CFF, sem cores em bitmap e em estilo normal; no máximo 12 fontes
e 64 MiB somados, porque ficam na memória. Os bytes são conferidos antes
(altura positiva, `hhea`, `hmtx`, sem `CBDT`/`sbix`), porque uma reserva que
o `rats-wgpu` recusasse impediria a janela de abrir. Sem o fontconfig, não há reservas.
Emoji coloridos em bitmap (Noto Color Emoji) não aparecem: é um limite do
`ratatui-wgpu` 0.6.

## Título

O título acompanha o documento ativo: `● notas.md — projeto — rte`, com a
bolinha quando há alterações não salvas e o nome da pasta do projeto quando
há workspace. O `Viewer` entrega o título por `on_title` só quando ele muda;
o terminal não usa.

## Atalho e ícone

`data/rats-editor.desktop` e `data/icons/hicolor/scalable/apps/rats-editor.svg`
(folha de texto com cursor, nas cores do tema original).
O atalho usa `Exec=rte --gui %f`: o `rte` aceita um caminho só, então abrir
vários arquivos de uma vez pelo gerenciador inicia uma janela por arquivo.
`scripts/install-desktop.sh` instala os dois em `$XDG_DATA_HOME` (padrão
`~/.local/share`); o `rte` precisa estar no `PATH`. No X11 a janela é
associada ao atalho por `StartupWMClass=rte`. No Wayland a associação usa o
`app_id`, que o `rats-wgpu` ainda não deixa definir: até lá, o compositor pode
mostrar um ícone genérico na barra de tarefas.

## Escolha do frontend

`--gui` (ou `frontend.presentation = "gui"` na configuração) escolhe a
janela; ela só abre com `WAYLAND_DISPLAY` ou `DISPLAY` definidos. Sem
servidor gráfico, o `rte` sai com o erro de frontend indisponível, como a
TUI faz fora de um terminal.

## Teste

`scripts/open-window.sh target/debug/rte` abre a janela numa tela virtual
(Xvfb com a GPU emulada pela CPU), confere o título, digita com o Caps Lock,
salva, sai e confere o arquivo. O CI roda esse script.

## Uso real (parte 3)

O Beck abriu a janela na máquina dele (X11, placa NVIDIA) em 31/12/2026: título,
fonte, cores e realce corretos. Faltava o cursor, desenhado nesta parte.

O wgpu tenta o OpenGL além do Vulkan e a `libEGL` escreve avisos no terminal
(`failed to create dri2 screen`). São inofensivos. O `rats-wgpu` cria a
instância do wgpu com todos os backends, sem ler `WGPU_BACKEND`; escolher só o
Vulkan precisa de uma opção nele. Ainda faltam o `app_id` no Wayland e emojis
coloridos (limite do `ratatui-wgpu` 0.6).
