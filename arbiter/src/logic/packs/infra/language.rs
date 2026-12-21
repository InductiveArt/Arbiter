use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances deployment manifests state: a rule held, or never with the
// reason a manifest cannot break it. A rule they do not name is open.
pub static STANCES: Stances = Stances(&[
    (
        "reexport",
        Never("a manifest declares state; it imports nothing"),
    ),
    (
        "self-entry",
        Never("a manifest declares state; it imports nothing"),
    ),
    (
        "interior-import",
        Never("a manifest declares state; it imports nothing"),
    ),
    (
        "hidden-name",
        Never("a manifest declares state; it names no symbols"),
    ),
    (
        "crowded-import",
        Never("a manifest declares state; it imports nothing"),
    ),
    (
        "private-import",
        Never("a manifest declares state; it imports nothing"),
    ),
    (
        "phantom-import",
        Never("a manifest declares state; it imports nothing"),
    ),
    ("comment-overreach", Held),
    (
        "undeclared-dependency",
        Never("a manifest's third parties are images, pinned by digest"),
    ),
    (
        "unused-dependency",
        Never("a manifest's third parties are images, pinned by digest"),
    ),
    (
        "undeclared-protocol",
        Never("a manifest declares state; it names no classes"),
    ),
    ("unpinned-image", Held),
    (
        "tautology",
        Never("a manifest declares state; it asserts nothing"),
    ),
    (
        "stale-suppression",
        Never("a manifest's third parties are images, pinned by digest"),
    ),
    (
        "untested-branch",
        Never("a manifest declares state; nothing of it executes"),
    ),
    (
        "remote-generator",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
    (
        "stale-generated",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
    (
        "inter-language-break",
        Never("the proto pack checks every unit's buf.gen.yaml, whatever its language"),
    ),
]);

pub const LABEL: &str = "infra";

pub fn handles(name: &str) -> bool {
    name.ends_with(".yaml") || name.ends_with(".yml")
}
