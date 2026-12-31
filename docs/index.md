# rats-editor

`rte` é o ponto de entrada do editor nativo de texto e código do ecossistema rats.
Nesta versão de desenvolvimento, o CLI analisa os argumentos e inicializa o estado com
o modo de interface, o frontend e o perfil de edição selecionados. O estado central
modela ciclo de vida, documentos abertos, alterações não salvas e confirmações.
As configurações são tipadas, validadas e resolvidas em camadas em memória, e a
interface lógica descreve painéis, foco, grupos, paleta e explorador para os frontends.
Erros têm códigos estáveis, logs omitem dados sensíveis e operações externas exigem
autorização.

```{toctree}
:maxdepth: 2

guide/usage
reference/cli
architecture/foundation
architecture/application-state
architecture/modes
architecture/commands
architecture/documents
architecture/configuration
architecture/interface
architecture/security
architecture/review
architecture/workspace
architecture/text-engine
architecture/platform
architecture/tui
architecture/gui
architecture/lsp
development/contributing
changelog
fundacao-rust
```

<a href="rustdoc/rte_core/index.html">Abrir a referência do núcleo (<code>rte_core</code>) em Rustdoc</a> ·
<a href="rustdoc/rte_text/index.html">motor de texto (<code>rte_text</code>)</a>
