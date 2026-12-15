use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;

use tree_sitter::Language;

use crate::logic::core::repository::Repo;
use crate::logic::core::stance::Stance::Held;
use crate::logic::core::stance::Stance::Never;
use crate::logic::core::stance::Stance::Open;
use crate::logic::core::stance::Stances;

// The language's stance on every rule a pack answers: held, open, or never
// with the reason TypeScript cannot break it.
pub static STANCES: Stances = Stances {
    reexport: Held,
    self_entry: Held,
    interior_import: Held,
    hidden_name: Held,
    crowded_import: Held,
    private_import: Never(
        "a package offers only the routes its manifest exports; the interior-import law holds the rest",
    ),
    phantom_import: Held,
    comment_overreach: Held,
    undeclared_dependency: Held,
    unused_dependency: Held,
    undeclared_protocol: Held,
    unpinned_image: Never("the language names no container images"),
    tautology: Held,
    stale_suppression: Held,
    unset_dial: Held,
    lowered_dial: Held,
    untested_branch: Open,
    off_channel_dependency: Held,
    remote_generator: Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    ),
    stale_generated: Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    ),
    inter_language_break: Never(
        "the proto pack checks every unit's buf.gen.yaml, whatever its language",
    ),
};

pub const LABEL: &str = "typescript";

pub const MANIFEST: &str = "package.json";

pub const LOCKFILES: &[&str] = &["pnpm-lock.yaml", "package-lock.json"];

// The folder a package is built into.
pub const OUTPUT: &str = "dist";

pub const OUTPUTS: &[&str] = &["node_modules", OUTPUT];

pub const AXIOMS: &[&str] = &["node", "npx"];

pub const ADAPTER: &str = include_str!("../../../../packs/typescript/ecosystem.toml");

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

// Storybook's convention: each named export of a stories file is a story the
// runner loads by its own glob, and no import ever names one.
pub fn roots(repo: &Repo) -> Vec<PathBuf> {
    repo.files
        .iter()
        .filter(|file| {
            file.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| handles(name) && name.contains(".stories."))
        })
        .cloned()
        .collect()
}

// What protobuf's generators write for TypeScript, by file name.
pub fn generated(name: &str) -> bool {
    name.ends_with("_pb.ts") || name.ends_with(".pb.ts")
}
