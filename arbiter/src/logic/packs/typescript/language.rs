use std::ffi::OsStr;
use std::path::Path;

use tree_sitter::Language;

use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stances;

// The stances the language states: a rule held, or never with the reason
// TypeScript cannot break it. A rule it does not name is open.
pub static STANCES: Stances = Stances(&[
    ("reexport", Held),
    ("self-entry", Held),
    ("interior-import", Held),
    ("hidden-name", Held),
    ("crowded-import", Held),
    ("private-import", Never(
        "a package offers only the routes its manifest exports; the interior-import law holds the rest",
    )),
    ("phantom-import", Held),
    ("comment-overreach", Held),
    ("undeclared-dependency", Held),
    ("unused-dependency", Held),
    ("undeclared-protocol", Held),
    ("unpinned-image", Never("the language names no container images")),
    ("tautology", Held),
    ("stale-suppression", Held),
    ("unset-dial", Held),
    ("lowered-dial", Held),
    ("off-channel-dependency", Held),
    ("remote-generator", Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    )),
    ("stale-generated", Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    )),
    ("inter-language-break", Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    )),
]);

pub const LABEL: &str = "typescript";

pub const MANIFEST: &str = "package.json";

pub const LOCKFILES: &[&str] = &["pnpm-lock.yaml", "package-lock.json"];

// The folder a package is built into.
pub const OUTPUT: &str = "dist";

pub const OUTPUTS: &[&str] = &["node_modules", OUTPUT];

pub const AXIOMS: &[&str] = &["node", "npx"];

pub const ADAPTER: &str = include_str!("../../../../packs/typescript/ecosystem.toml");

pub const CONVENTIONS: &str = include_str!("../../../../packs/typescript/conventions.toml");

pub const CONFIGS: &[(&str, &str)] = &[(
    "biome.jsonc",
    include_str!("../../../../packs/typescript/biome.jsonc"),
)];

// The compiler options the bar demands.
pub const BAR: &str = include_str!("../../../../packs/typescript/bar.toml");

// The grammar a file is parsed by, as the compiler reads it: a `.ts`, `.mts`
// or `.cts` file never holds JSX and may cast with `<T>`, and any other file
// may hold JSX.
pub fn grammar(file: &Path) -> Language {
    let jsx_free = file
        .extension()
        .is_some_and(|extension| ["ts", "mts", "cts"].map(OsStr::new).contains(&extension));
    if jsx_free {
        tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into()
    } else {
        tree_sitter_typescript::LANGUAGE_TSX.into()
    }
}

pub fn handles(name: &str) -> bool {
    !name.ends_with(".d.ts") && (name.ends_with(".ts") || name.ends_with(".tsx"))
}

// What protobuf's generators write for TypeScript, by file name.
pub fn generated(name: &str) -> bool {
    name.ends_with("_pb.ts") || name.ends_with(".pb.ts")
}

// JavaScript beside the TypeScript, by file name: read for what it uses,
// since a name it imports is used, and judged by nothing.
pub fn scripted(name: &str) -> bool {
    [".js", ".jsx", ".mjs", ".cjs"]
        .iter()
        .any(|ending| name.ends_with(ending))
}

// Whether no finding lands in a file of this name: what a generator wrote,
// and a script.
pub fn unjudged(name: &str) -> bool {
    generated(name) || scripted(name)
}
