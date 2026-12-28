# Frente L, parte 4: substituir no projeto (L.4)

Plano: "rats-editor — próxima etapa" (Claude Doc), opção C, atividade L.4.

Objetivo: prévia com arquivos e contagens, desmarcar arquivos, confirmação por
diálogo. Gravação atômica pelo `FsStore` com a checagem de conflito do salvar.
Documentos abertos recebem a troca no buffer, com desfazer; os fechados são
gravados direto.

Escopo entregue:

- `rte_text::Pattern::replace_all` (troca em texto solto, com `$1`);
- `FileMatches::stamp`: marca do arquivo lida pela busca;
- `src/platform/project_replace.rs`: `replace_in_file` (recusa arquivo
  alterado, link simbólico, somente leitura, não UTF-8; mantém a BOM);
- painel Busca: campo "Substituir" (Ctrl+H, Tab), `[x]`/`[ ]` por arquivo
  (Alt+X), Alt+A ou Enter no campo pedem confirmação (`Modal::ProjectReplace`);
- relatório na linha de avisos e nova busca depois da troca.

## Roteiro manual

1. `cargo run -- --dev .`, Alt+F, `gato`, Enter.
2. Ctrl+H, digitar `rato`; Alt+X num arquivo para tirá-lo.
3. Alt+A, ← e Enter: os arquivos fechados mudam no disco; um aberto muda só
   no texto (Ctrl+Z desfaz).
4. Mudar um arquivo fora do editor entre a busca e o Alt+A: ele fica de fora.
