//! Motor de texto simples do rats-editor.
//!
//! Este crate vai reunir o buffer, as fronteiras de grafema, as posições, o
//! cursor, a seleção, as operações de edição e o histórico (Frente J do plano
//! de integração). Ele não conhece nenhum tipo do editor: depende apenas de
//! bibliotecas genéricas, para que possa ser extraído como biblioteca
//! compartilhada com o rats-writer sem refatoração.
//!
//! Por enquanto o crate só demarca essa fronteira.

#![forbid(unsafe_code)]
