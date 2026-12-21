# Implementação do rats-editor — Frente F (Configurações)

Data: 21/12/2026. Origem: depois do merge da Frente E, Beck pediu para seguir
com o rats-editor, inclusive trabalhando na nuvem enquanto estivesse longe do PC.
Regra: PR só é mesclado com o ok do Beck.

## Contexto obrigatório

- `AGENTS.md` da raiz e do projeto, `plano-implementacao-independente.md`,
  `funcionalidades.md` (seções 2, 4, 20 e 22) e os documentos de arquitetura
  das frentes B a E.
- Só biblioteca padrão. Não ler nem gravar arquivos: isso é do `rats-config`
  (`app_dirs`, `load`, `save` com serde). Ignorar RBC, RBE e RBM.

## Fluxo Git

Worktree e branch `feat/fase-f-configuracoes` a partir da `develop`; PR para
`develop` com code review; mesclar apenas com autorização do Beck.

## Escopo — 12 atividades

1. Preferências: `Settings` com nove seções e chaves estáveis.
2. Inicialização: modo, frontend, restaurar sessão, tela inicial; CLI vence.
3. Modos: regiões preferidas por modo (`modes.<modo>.<região>`) e
   `remember-layout`.
4. Frontend: bordas e mouse da TUI, raio dos cantos da GUI.
5. Perfis: keymap, nome do perfil personalizado, tecla líder.
6. Aparência: tema, fonte, tamanho, altura de linha, ligaduras, densidade,
   animações, alto contraste, escala.
7. Comportamento textual: tabulação, indentação, numeração, quebra, pares,
   espaços finais, quebra final, fim de linha, réguas.
8. Salvamento: automático, espera, mudanças externas, recuperação, formatar.
9. Segurança: processos externos, links para fora do workspace, arquivos grandes.
10. Logging: nível, diretório absoluto, retenção, tamanho, registrar caminhos.
11. Validação: por chave em `set`, completa em `validate`, camadas em `resolve`
    (valor inválido mantém o anterior; workspace não altera segurança nem logging).
12. Testes em memória (`tests/settings.rs`).

## Validação

fmt, check, build, test, test --doc, clippy `-D warnings`, `docs/build.sh` com
`RUSTDOCFLAGS="-D warnings"`, `git diff --check`, todos com `--jobs 5`; testes
também com Rust 1.92.
