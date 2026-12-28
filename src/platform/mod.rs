//! Integração com o sistema operacional: disco, configuração, sessão e logs
//! (Frente I). O núcleo em `rte-core` continua só com a biblioteca padrão; tudo
//! o que toca o sistema de arquivos ou bibliotecas externas fica aqui.

pub mod access;
pub mod dirs;
pub mod encoding;
pub mod external;
pub mod fs_store;
pub mod logging;
pub mod project_replace;
pub mod project_search;
pub mod session_file;
pub mod settings_files;
pub mod startup;
pub mod workspace;

pub use dirs::Directories;
pub use fs_store::FsStore;
