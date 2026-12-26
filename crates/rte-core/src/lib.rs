//! Núcleo do rats-editor (`rte`).
//!
//! Estado da aplicação, documentos, modos, comandos, configurações, interface
//! lógica, segurança e diagnóstico, sem dependências além da biblioteca padrão.
//! Disco real, logs e frontends ficam no crate do executável.

#![forbid(unsafe_code)]

pub mod app;
pub mod cli;
pub mod commands;
pub mod config;
pub mod diagnostics;
pub mod error;
pub mod frontend;
pub mod identity;
pub mod keymap;
pub mod modes;
pub mod paths;
pub mod security;
pub mod ui;
pub mod workspace;
