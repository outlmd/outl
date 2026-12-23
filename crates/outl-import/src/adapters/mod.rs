//! Source adapters. One module per dialect.

pub(crate) mod asset_scan;
pub mod evernote;
pub mod logseq;
pub mod logseq_db;
pub mod markdown;
pub mod obsidian;
pub mod roam;
pub(crate) mod scan;

pub use evernote::EvernoteAdapter;
pub use logseq::LogseqAdapter;
pub use logseq_db::LogseqDbAdapter;
pub use markdown::MarkdownAdapter;
pub use obsidian::ObsidianAdapter;
pub use roam::RoamAdapter;
