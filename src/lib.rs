//! `xpaper` builds journal papers from Markdown.
//!
//! It discovers numbered Markdown sections and appendices in a project,
//! converts them to LaTeX with its built-in writer, assembles the document
//! from an embedded publisher profile, and typesets it with `latexmk`.

pub mod assets;
pub mod bib;
pub mod builder;
pub mod config;
pub mod diag;
pub mod discover;
pub mod equations;
pub mod figures;
pub mod init;
pub mod layout;
pub mod listings;
pub mod markdown;
pub mod paper;
pub mod pictures;
pub mod preprocess;
pub mod publishers;
pub mod section;
pub mod template;
pub mod watch;

pub use builder::BuildOptions;
pub use config::{Affiliation, Author, Config, Engine};
pub use discover::{Paper, Section};
