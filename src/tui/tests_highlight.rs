//! Realce de sintaxe na tela (K.05).

use super::tests::{Fixture, screen_buffer};
use super::*;
use rte_core::modes::Mode;
use std::fs;

#[test]
fn colors_rust_keywords_and_shows_the_language() {
    let fixture = Fixture::new();
    let viewer = fixture.viewer(
        &fixture.project.path().join("src/main.rs"),
        Mode::Development,
    );
    let buffer = screen_buffer(&viewer, 100, 8);
    let keyword = viewer.theme.syntax("keyword");
    // Linha 1 do texto: "fn main() {" depois da numeração e da aba.
    let row = 1;
    let fn_cell = (0..buffer.area.width)
        .find(|&x| buffer[(x, row)].symbol() == "f" && buffer[(x + 1, row)].symbol() == "n")
        .unwrap();
    assert_eq!(Some(buffer[(fn_cell, row)].fg), keyword);
    let status: String = (0..buffer.area.width)
        .map(|x| buffer[(x, buffer.area.height - 1)].symbol().to_owned())
        .collect();
    assert!(status.contains("Rust"), "{status}");
}

#[test]
fn plain_text_has_no_language() {
    let fixture = Fixture::new();
    let path = fixture.project.path().join("notas.txt");
    fs::write(&path, "fn não é palavra-chave aqui\n").unwrap();
    let viewer = fixture.viewer(&path, Mode::Development);
    let buffer = screen_buffer(&viewer, 100, 8);
    let status: String = (0..buffer.area.width)
        .map(|x| buffer[(x, buffer.area.height - 1)].symbol().to_owned())
        .collect();
    assert!(!status.contains("Rust"), "{status}");
}
