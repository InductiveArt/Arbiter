pub mod digest;

// The one version the whole binary stamps: the gate's snapshot and the adopted
// files both name this. It sits in core because every
// plane that stamps it already stands on core.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub mod allowlist;
pub mod cone;
pub mod contracts;
pub mod conventions;
pub mod declarations;
pub mod definition;
pub mod drift;
pub mod ecosystems;
pub mod edge;
pub mod files;
pub mod generated;
pub mod git;
pub mod glob;
pub mod graph;
pub mod graph_data;
pub mod home;
pub mod language;
pub mod ledger_entry;
pub mod listing;
pub mod markers;
pub mod measures;
pub mod pack;
pub mod paths;
pub mod prose;
pub mod reader;
pub mod reading_cache;
pub mod reference;
pub mod repository;
pub mod rule;
pub mod sha256;
pub mod stance;
pub mod standing;
pub mod subjects;
pub mod suppression;
pub mod toolchains;
pub mod trees;
pub mod unit_use;
pub mod units;
pub mod user_record;
pub mod violation;
pub mod word;
