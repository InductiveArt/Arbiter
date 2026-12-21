use std::path::Path;

use tree_sitter::Language;

use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances the language states: a rule held, or never with the reason
// C++ cannot break it. A rule it does not name is open.
pub static STANCES: Stances = Stances(&[
    (
        "crowded-import",
        Never("an include names one header by syntax"),
    ),
    (
        "private-import",
        Never("an include names a header by path; the language marks no header private"),
    ),
    ("comment-overreach", Held),
    (
        "unpinned-image",
        Never("the language names no container images"),
    ),
    (
        "remote-generator",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
]);

pub const LABEL: &str = "cpp";

pub fn grammar() -> Language {
    tree_sitter_cpp::LANGUAGE.into()
}

pub fn handles(name: &str) -> bool {
    let Some(extension) = name.rsplit('.').next() else {
        return false;
    };
    matches!(extension, "cc" | "cpp" | "cxx" | "h" | "hh" | "hpp")
}

// A header is where a C++ unit offers its names.
pub fn is_header(file: &Path) -> bool {
    matches!(
        file.extension().and_then(|extension| extension.to_str()),
        Some("h" | "hh" | "hpp")
    )
}
