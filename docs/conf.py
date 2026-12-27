"""Configuração Sphinx do rats-editor."""

from pathlib import Path
import tomllib

ROOT = Path(__file__).resolve().parent.parent
with (ROOT / "Cargo.toml").open("rb") as manifest:
    # A versão é compartilhada pelos crates em `[workspace.package]`.
    release = tomllib.load(manifest)["workspace"]["package"]["version"]

project = "rats-editor"
language = "pt_BR"
extensions = ["myst_parser"]
source_suffix = {".md": "markdown"}
templates_path = ["_templates"]
exclude_patterns = ["_build"]
html_theme = "alabaster"
html_static_path = ["_static"]
html_css_files = ["rats.css"]
