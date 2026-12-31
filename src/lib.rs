//! Biblioteca do executável `rte`: a integração do núcleo com o sistema.
//!
//! O estado, os modos, os comandos e as políticas ficam em [`rte_core`]; o
//! motor de texto, em `rte_text`. Esta biblioteca liga os dois ao disco, ao
//! `rats-config` e ao `rats-logging`.

#![forbid(unsafe_code)]

pub mod documents;
pub mod gui;
pub mod highlight;
pub mod lsp;
pub mod platform;
pub mod tui;
