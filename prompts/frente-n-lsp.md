# Frente N: servidores de linguagem (LSP)

Plano: "rats-editor — próxima etapa" (Claude Doc), opção B. Iniciada em
29/12/2026 por orientação do coordenador, enquanto o teste da janela (Frente
M, parte 3) espera a máquina do Beck.

## Partes

1. **Diagnósticos (este PR):** cliente JSON-RPC, tabela de servidores,
   autorização por execução, sincronização com texto inteiro, diagnósticos
   na tela e F8/Shift+F8.
2. **Hover e ir para a definição (feita):** Alt+K abre a documentação numa
   caixa, F12 vai para a definição e Alt+B volta (Alt+← já troca de
   documento).
3. **Completar código (feita):** Ctrl+Espaço e gatilhos do servidor, lista
   filtrada ao digitar, `textEdit` e `additionalTextEdits` num só desfazer.
4. **Renomear e ações de código:** com prévia das mudanças em vários arquivos.
5. **Símbolos `@` e `#` na paleta.**
6. **Configuração por linguagem e mudanças incrementais.**

## Roteiro manual da parte 1

1. Num projeto Cargo com `let x: i32 = "texto";` em `src/main.rs`, rodar
   `rte --dev src/main.rs`.
2. O diálogo pede para iniciar o rust-analyzer; escolher "Iniciar".
3. Em alguns segundos a barra mostra `✖ 1 ⚠ 0` e o trecho fica sublinhado.
4. F8 seleciona o erro e a barra de avisos mostra a mensagem.
5. Ctrl+Q: o processo do rust-analyzer termina junto.

## Roteiro manual da parte 2

1. No mesmo projeto, com `mod util;` e `util::dobro(2)` em `main.rs`, pôr o
   cursor em `dobro` e apertar Alt+K: a caixa mostra a assinatura e a
   documentação.
2. F12 abre `util.rs` com `dobro` selecionado; Alt+B volta a `main.rs`.

## Roteiro manual da parte 3

1. Numa linha nova de `main`, digitar `util::`: a lista mostra `dobro`.
   Enter completa.
2. Digitar `x.co`: a lista fica com `count_ones`, `count_zeros` e outros;
   ↓ e Tab escolhem. Esc fecha sem mudar nada.
3. Ctrl+Espaço no meio de uma palavra pede a lista à mão.
