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
4. **Renomear (feito) e ações de código (pendente):** F2 aplica as trocas
   em todos os arquivos sem gravar; os documentos modificados servem de
   prévia (revisar e salvar, ou desfazer). Ações de código ficam pendentes.
5. **Símbolos `@` e `#` na paleta (feito).**
6. **Configuração por servidor (feita) e mudanças incrementais
   (pendente):** seção `[lsp]` com `command`, `args`, `languages`,
   `settings`, `initialization-options` e `enabled`; o workspace só usa
   `enabled = false`. A sincronização continua com o texto inteiro.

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

## Roteiro manual da parte 4

1. Em `main.rs`, cursor em `dobro`, F2, trocar por `triplo`, Enter: a barra
   diz "Renomeado: 2 trocas em 2 arquivos" e `util.rs` aparece como aba
   modificada. Nada foi gravado.
2. Ctrl+P e `@`: lista `util` e `main`; Enter vai ao símbolo.
3. Ctrl+P e `#dob`: lista `dobro` em `src/util.rs`; Enter abre e Alt+B volta.

## Roteiro manual da parte 6

1. Em `~/.config/rats/rats-editor/config.toml`:

   ```toml
   [lsp.rust-analyzer]
   command = "/caminho/absoluto/do/rust-analyzer"
   settings = { rust-analyzer = { check = { command = "clippy" } } }
   ```

   Abrir `main.rs` no modo Desenvolvimento: o diálogo mostra o caminho
   configurado; os avisos do clippy aparecem nos diagnósticos.
2. Em `.rats/editor.toml` do projeto, `[lsp.rust-analyzer]` com
   `enabled = false`: o editor não pergunta mais. Um `command` ali é ignorado
   e registrado no log (`config.lsp-invalid`).
