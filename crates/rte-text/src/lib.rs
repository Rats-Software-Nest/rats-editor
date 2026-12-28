//! Motor de texto simples do rats-editor.
//!
//! Reúne o buffer, as fronteiras de grafema, as posições, o cursor, a seleção,
//! as operações de edição, o histórico e a busca (Frente J do plano de
//! integração; veja `docs/architecture/text-engine.md`). O texto não tem formatação rica: o rats-writer terá o próprio
//! modelo, e as partes comuns (buffer, Unicode, cursor, seleção e histórico)
//! poderão ser compartilhadas quando este crate virar biblioteca.
//!
//! O crate não conhece nenhum tipo do editor. Ele depende só da `ropey`, da
//! `unicode-segmentation` e da `unicode-width`, e o CI confere que continua
//! assim (`scripts/check-crates.sh`).
//!
//! ```
//! use rte_text::{EditOptions, LineEnding, TextEditor};
//!
//! let mut editor: TextEditor = TextEditor::from_text("fn main() {}\r\n", LineEnding::Lf, EditOptions::default());
//! editor.move_document_end(false);
//! editor.insert("// fim");
//! assert_eq!(editor.text(), "fn main() {}\n// fim");
//! editor.undo();
//! assert_eq!(editor.buffer().serialize(), "fn main() {}\r\n");
//! ```

#![forbid(unsafe_code)]

pub mod buffer;
pub mod edit;
pub mod editor;
pub mod history;
pub mod line_ending;
pub mod pattern;
pub mod search;
pub mod selection;
pub mod storage;
pub mod unicode;

pub use buffer::{Buffer, Position};
pub use edit::{Change, Transaction};
pub use editor::{Direction, EditOptions, SaveOptions, TextEditor};
pub use history::{EditKind, Entry, History};
pub use line_ending::LineEnding;
pub use pattern::{Pattern, PatternError};
pub use search::SearchOptions;
pub use selection::Selection;
pub use storage::{RopeStorage, StringStorage, TextStorage};
