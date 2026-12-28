# Frente K, parte 6 — mouse e área de transferência (K.10 e K.11)

Objetivo: usar o mouse no `rte` e copiar, recortar e colar texto, inclusive
de e para a área de transferência do sistema quando o terminal deixa.

Escopo entregue:

- `src/tui/mouse.rs`: geometria clicável de cada desenho (`Hits`: texto,
  abas, explorador, botões do diálogo);
- clique no texto, arrastar para selecionar (rolando nas bordas),
  Shift+clique, clique em abas, explorador, botões de diálogo e resultados da
  paleta; clique fora da paleta a fecha;
- Ctrl+C, Ctrl+X e Ctrl+V com registro interno e OSC 52 (até 74 000 bytes);
- `rte-text`: `TextEditor::paste`, colagem como passo próprio de desfazer;
- `Paste` do terminal (já entregue pelo `rats-terminal` 4f6f6ad, mas
  ignorado até aqui) no documento, no "Salvar como" e na paleta.

Fora desta parte: `Event::Text` (Caps Lock), que depende da promoção do
`rats-terminal` à `main`; clique duplo para selecionar palavra; botão do meio;
ler a área de transferência do sistema (OSC 52 de leitura é recusado pela
maioria dos terminais).

## Roteiro manual

1. `cargo run -- --dev .`: clicar no texto move o cursor; arrastar seleciona.
2. Clicar numa pasta do explorador expande; num arquivo, abre. Clicar nas abas
   troca de documento.
3. Selecionar, Ctrl+C, colar em outro programa: funciona em terminais com OSC
   52 (kitty, WezTerm, foot, Alacritty, iTerm2; no tmux, `set-clipboard on`).
4. Copiar texto de outro programa e Ctrl+Shift+V no `rte`: o texto entra
   inteiro e Ctrl+Z desfaz num passo.
5. Ctrl+W com alterações: clicar em "Fechar sem salvar".
