use tree_sitter::Language;

use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances the language states: a rule held, or never with the reason
// Python cannot break it. A rule it does not name is open.
pub static STANCES: Stances = Stances(&[
    ("reexport", Held),
    (
        "self-entry",
        Never("an __init__ stays empty, so a unit has no barrel of its own to enter"),
    ),
    (
        "interior-import",
        Never("a module is imported by its defining path; python declares no routes"),
    ),
    ("hidden-name", Held),
    ("crowded-import", Held),
    ("private-import", Held),
    ("phantom-import", Held),
    ("comment-overreach", Held),
    ("undeclared-dependency", Held),
    ("unused-dependency", Held),
    ("undeclared-protocol", Held),
    (
        "unpinned-image",
        Never("the language names no container images"),
    ),
    ("tautology", Held),
    ("stale-suppression", Held),
    ("unset-dial", Held),
    ("lowered-dial", Held),
    ("off-channel-dependency", Held),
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

pub const LABEL: &str = "python";

pub const MANIFEST: &str = "pyproject.toml";

pub const LOCKFILES: &[&str] = &["uv.lock"];

pub const OUTPUTS: &[&str] = &["__pycache__"];

// What uv, pytest and the type checker each look for by name up the
// folders; a `pyproject.toml` above a unit is its workspace's, and pytest
// reads each `conftest.py` on its way down to a test.
pub const SETTINGS: &[&str] = &[
    "pyproject.toml",
    "uv.toml",
    ".python-version",
    "pytest.ini",
    ".pytest.ini",
    "tox.ini",
    "setup.cfg",
    "conftest.py",
    "pyrightconfig.json",
];

pub const AXIOMS: &[&str] = &["uv"];

pub const ADAPTER: &str = include_str!("../../../../packs/python/ecosystem.toml");

pub const CONVENTIONS: &str = include_str!("../../../../packs/python/conventions.toml");

pub const CONFIGS: &[(&str, &str)] = &[(
    "ruff.toml",
    include_str!("../../../../packs/python/ruff.toml"),
)];

// What the bar refuses in a manifest, and the aliases it allows.
pub const BAR: &str = include_str!("../../../../packs/python/bar.toml");

pub fn grammar() -> Language {
    tree_sitter_python::LANGUAGE.into()
}

pub fn handles(name: &str) -> bool {
    name.ends_with(".py")
}
