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

## Escolha do frontend

`--gui` (ou `frontend.presentation = "gui"` na configuração) escolhe a
janela; ela só abre com `WAYLAND_DISPLAY` ou `DISPLAY` definidos. Sem
servidor gráfico, o `rte` sai com o erro de frontend indisponível, como a
TUI faz fora de um terminal.

## Teste

`scripts/open-window.sh target/debug/rte` abre a janela numa tela virtual
(Xvfb com a GPU emulada pela CPU), digita com o Caps Lock, salva, sai e
confere o arquivo. O CI roda esse script.

## Próximas partes

Título da janela com o documento ativo, fontes de reserva para caracteres
que a principal não tem, e o arquivo `.desktop` com o ícone.
