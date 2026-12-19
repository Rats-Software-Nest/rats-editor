# Arquitetura da Fase A

O binário usa `args_os` e entrega os argumentos ao parser em `cli`.
O parser devolve uma ação informativa ou opções de lançamento tipadas.
`config` aplica seleções explícitas sobre as preferências padrão e resolve o
destino de logs. `app` monta o estado inicial com essas preferências e com o alvo
de `workspace`. A seleção apresentada ao frontend independe de `modes` e `keymap`.
O caminho permanece como `PathBuf` até a camada que futuramente abrirá o alvo.

O parser nativo, os enums de seleção, as preferências e o alvo do workspace vêm
da fundação preparada em nuvem. O estado conserva os dados usados pelo lançamento; o estado central da Frente B
está descrito em [Estado da aplicação](application-state.md).
As estruturas de buffer, layout e transições de comandos pertencem aos respectivos
marcos de edição e interface. A indisponibilidade de TUI ou GUI fica concentrada
no ponto de inicialização para que o executável reporte qual frontend foi solicitado.

O crate usa a biblioteca padrão. O projeto integra as bibliotecas rats à medida que
os contratos e as versões estáveis da `main` estiverem disponíveis. A configuração
de aplicação decide defaults, diagnóstico e caminhos. A futura integração com
`rats-logging` fornecerá os mecanismos de coleta. O tratamento de erros distingue
argumentos, configuração, inicialização e execução, preservando a origem tipada.

O manifesto mantém `0.1.0-alpha.1` e `publish = false`, com distribuição futura
de binários via GitHub Releases. A licença do projeto depende de definição formal.
