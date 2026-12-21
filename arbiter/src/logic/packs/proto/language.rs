use tree_sitter::Language;

use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances the language states: a rule held, or never with the reason
// a contract cannot break it. A rule it does not name is open.
pub static STANCES: Stances = Stances(&[
    ("reexport", Never("proto has no re-export form")),
    ("self-entry", Never("a contract declares no routes")),
    ("interior-import", Never("a contract declares no routes")),
    ("hidden-name", Never("proto has no alias form")),
    (
        "crowded-import",
        Never("an import names one file by syntax"),
    ),
    (
        "private-import",
        Never("a contract offers every file it declares; no file is private"),
    ),
    (
        "phantom-import",
        Never("the contract is the source others generate from"),
    ),
    ("comment-overreach", Held),
    ("undeclared-dependency", Held),
    ("unused-dependency", Held),
    (
        "undeclared-protocol",
        Never("a contract declares shapes, never classes"),
    ),
    (
        "unpinned-image",
        Never("the language names no container images"),
    ),
    ("tautology", Never("nothing of a contract executes")),
    ("stale-suppression", Held),
    (
        "untested-branch",
        Never("a contract declares shapes; nothing of it executes"),
    ),
    ("remote-generator", Held),
    ("stale-generated", Held),
    ("inter-language-break", Held),
]);

pub const LABEL: &str = "proto";

pub const MANIFEST: &str = "buf.yaml";

pub const AXIOMS: &[&str] = &["npx"];

pub const ADAPTER: &str = include_str!("../../../../packs/proto/ecosystem.toml");

pub fn grammar() -> Language {
    tree_sitter_proto::LANGUAGE.into()
}

pub fn handles(name: &str) -> bool {
    name.ends_with(".proto")
}
