# Texto digitado pelo Event::Text (pendência da Frente K)

Objetivo: resolver o Caps Lock e os acentos compostos no terminal usando o
`Event::Text` do `rats-terminal` v0.2.0.

Escopo entregue:

- `rats-terminal` fixado na tag `v0.2.0` (mesmo `rats-runtime` d91f062 e
  `rats-input` v0.1.1 do restante do grafo);
- texto inserido só a partir do `Event::Text` (`Viewer::typed_text`), no
  documento, no campo do "Salvar como" e na consulta da paleta; a tecla
  (`Event::Key`) fica só para atalhos; `keys::typed` removido;
- cópia para o sistema pelo pedido de clipboard do host
  (`View::take_clipboard_request`), em vez de escrever OSC 52 direto no stdout;
  `ClipboardError` vira aviso.

## Roteiro manual

1. `cargo run -- --minimal README.md`, ligar o Caps Lock e digitar: as letras
   entram em maiúsculas.
2. Teclas mortas (`´` + `e`) e IME confirmam o texto composto.
3. Selecionar e Ctrl+C: o texto vai para a área de transferência nos terminais
   com OSC 52.
