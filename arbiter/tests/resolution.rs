use std::fs;
use std::path::PathBuf;

use arbiter::logic::core::definition::Def;
use arbiter::logic::core::graph::Graph;
use arbiter::logic::laws;
use arbiter::logic::packs::graphed;

// A repository written for one test, gone when the test is.
struct Written {
    root: PathBuf,
    found: Graph,
}

impl Written {
    fn new(name: &str, files: &[(&str, &str)]) -> Written {
        let root =
            std::env::temp_dir().join(format!("arbiter-resolution-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for (file, content) in files {
            let at = root.join(file);
            fs::create_dir_all(at.parent().expect("a file sits in a folder")).expect("writable");
            fs::write(at, content).expect("writable");
        }
        let found = graphed(&root.to_string_lossy()).expect("the folder exists");
        Written { root, found }
    }

    // Every file reaching the definition of a name in a file, sorted.
    fn users(&self, name: &str, file: &str) -> Vec<String> {
        let def = self
            .found
            .defs
            .iter()
            .position(|def| def.name == name && def.file.to_string_lossy() == file)
            .unwrap_or_else(|| panic!("{file} defines {name}"));
        let mut users: Vec<String> = self
            .found
            .edges
            .iter()
            .filter(|edge| edge.def == def)
            .map(|edge| edge.file.to_string_lossy().into_owned())
            .collect();
        users.sort();
        users.dedup();
        users
    }

    // What one rule says of the repository, each finding with its file.
    fn told(&self, rule: &str) -> Vec<String> {
        laws::findings(&self.found)
            .iter()
            .filter(|finding| finding.rule.as_deref() == Some(rule))
            .map(|finding| format!("{} {}", finding.file.to_string_lossy(), finding.reason))
            .collect()
    }

    // Every finding landing in a file, by what it says.
    fn landing(&self, file: &str) -> Vec<String> {
        laws::findings(&self.found)
            .into_iter()
            .filter(|finding| finding.file.to_string_lossy() == file)
            .map(|finding| finding.reason)
            .collect()
    }
}

impl Drop for Written {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

const CARGO: &str = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";

#[test]
fn a_rust_use_tree_reaches_every_name_it_binds_however_deep() {
    let written = Written::new(
        "use-tree",
        &[
            ("app/Cargo.toml", CARGO),
            (
                "app/src/lib.rs",
                "pub mod deps;\npub mod outer;\npub mod user;\n",
            ),
            (
                "app/src/deps.rs",
                "pub fn nested() {}\npub fn renamed() {}\npub fn whole() {}\npub fn starred() {}\npub fn untouched() {}\n",
            ),
            ("app/src/outer/mod.rs", "pub mod inner;\n"),
            ("app/src/outer/inner.rs", "pub fn deepest() {}\npub fn aliased() {}\n"),
            (
                "app/src/user.rs",
                "use crate::{\n    deps::{self, nested, renamed as other},\n    outer::{inner::{deepest}, inner as within},\n};\n\n\
                 pub fn go() {\n    nested();\n    other();\n    deps::whole();\n    deepest();\n    within::aliased();\n}\n",
            ),
        ],
    );
    for (name, file) in [
        ("nested", "app/src/deps.rs"),
        ("renamed", "app/src/deps.rs"),
        ("whole", "app/src/deps.rs"),
        ("deepest", "app/src/outer/inner.rs"),
        ("aliased", "app/src/outer/inner.rs"),
    ] {
        assert_eq!(written.users(name, file), ["app/src/user.rs"], "{name}");
    }
    assert!(written.users("untouched", "app/src/deps.rs").is_empty());
}

#[test]
fn a_rust_name_passes_through_the_modules_that_forward_it() {
    let written = Written::new(
        "forwarded",
        &[
            ("app/Cargo.toml", CARGO),
            ("app/src/lib.rs", "pub mod rules;\npub mod user;\n"),
            (
                "app/src/rules/mod.rs",
                "pub(crate) use sorting::*;\npub(crate) use naming::named;\n\nmod naming;\nmod sorting;\n",
            ),
            (
                "app/src/rules/sorting.rs",
                "pub(crate) fn sorted() {}\npub(crate) fn untouched() {}\n",
            ),
            ("app/src/rules/naming.rs", "pub(crate) fn named() {}\n"),
            (
                "app/src/user.rs",
                "use crate::rules;\n\npub fn go() {\n    rules::sorted();\n    rules::named();\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.users("sorted", "app/src/rules/sorting.rs"),
        ["app/src/user.rs"],
        "a glob forwards each name of its module"
    );
    assert_eq!(
        written.users("named", "app/src/rules/naming.rs"),
        ["app/src/rules/mod.rs", "app/src/user.rs"],
    );
    assert!(written
        .users("untouched", "app/src/rules/sorting.rs")
        .is_empty());
}

#[test]
fn a_rust_crate_is_rooted_where_its_manifest_says() {
    let manifest = format!("{CARGO}\n[[bin]]\nname = \"app\"\npath = \"crates/core/main.rs\"\n");
    let written = Written::new(
        "target",
        &[
            ("Cargo.toml", &manifest),
            (
                "crates/core/main.rs",
                "mod flags;\nmod messages;\n\nfn main() {\n    flags::parse::parsed();\n}\n",
            ),
            (
                "crates/core/messages.rs",
                "pub(crate) fn told() {}\npub(crate) fn untouched() {}\n",
            ),
            ("crates/core/flags/mod.rs", "pub(crate) mod parse;\n"),
            (
                "crates/core/flags/parse.rs",
                "pub(crate) fn parsed() {\n    crate::messages::told();\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.users("told", "crates/core/messages.rs"),
        ["crates/core/flags/parse.rs"]
    );
    assert_eq!(
        written.users("parsed", "crates/core/flags/parse.rs"),
        ["crates/core/main.rs"]
    );
    assert!(written
        .users("untouched", "crates/core/messages.rs")
        .is_empty());
}

#[test]
fn a_rust_crate_is_reached_by_the_name_its_unit_takes_it_under() {
    let written = Written::new(
        "members",
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\nheld_shapes = { path = \"crates/shapes\", package = \"shapes\" }\n",
            ),
            (
                "crates/shapes/Cargo.toml",
                "[package]\nname = \"shapes\"\nversion = \"0.1.0\"\n",
            ),
            (
                "crates/shapes/src/lib.rs",
                "pub fn inherited() {}\npub fn through_facade() {}\npub fn untouched() {}\n",
            ),
            (
                "crates/facade/Cargo.toml",
                "[package]\nname = \"facade\"\nversion = \"0.1.0\"\n\n[dependencies]\nshapes = { path = \"../shapes\" }\n",
            ),
            ("crates/facade/src/lib.rs", "pub extern crate shapes as held;\n"),
            (
                "crates/app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nheld_shapes = { workspace = true }\nfacade = { path = \"../facade\" }\n",
            ),
            (
                "crates/app/src/lib.rs",
                "enum Kind {\n    One,\n}\n\nfn go() {\n    use Kind::*;\n    held_shapes::inherited();\n    facade::held::through_facade();\n}\n",
            ),
        ],
    );
    for name in ["inherited", "through_facade"] {
        assert_eq!(
            written.users(name, "crates/shapes/src/lib.rs"),
            ["crates/app/src/lib.rs"],
            "{name}"
        );
    }
    assert!(written
        .users("untouched", "crates/shapes/src/lib.rs")
        .is_empty());
    for rule in ["undeclared-dependency", "unused-dependency"] {
        assert!(written.told(rule).is_empty(), "{:?}", written.told(rule));
    }
}

#[test]
fn a_rust_name_is_declared_by_its_library_s_name_its_target_s_table_or_its_file() {
    let written = Written::new(
        "declared",
        &[
            (
                "shapes/Cargo.toml",
                "[package]\nname = \"acme-shapes\"\nversion = \"0.1.0\"\n\n[lib]\nname = \"shapes\"\n",
            ),
            ("shapes/src/lib.rs", "pub fn round() {}\npub fn untouched() {}\n"),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\n\n[dependencies]\nacme-shapes = { path = \"../shapes\" }\n\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\nunread = \"1\"\n",
            ),
            (
                "app/src/lib.rs",
                "use libc::getpid;\nuse shapes::round;\n\nmacro_rules! pair {\n    () => {};\n}\npub(crate) use pair;\n\nfn go() {\n    round();\n    getpid();\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.users("round", "shapes/src/lib.rs"),
        ["app/src/lib.rs"]
    );
    assert!(written.users("untouched", "shapes/src/lib.rs").is_empty());
    assert!(
        written.told("undeclared-dependency").is_empty(),
        "{:?}",
        written.told("undeclared-dependency")
    );
    assert_eq!(
        written.told("unused-dependency"),
        ["app/Cargo.toml unread is declared, and nothing in the unit reaches it"]
    );
}

#[test]
fn a_typescript_specifier_leads_where_the_compiler_s_paths_say() {
    let written = Written::new(
        "paths",
        &[
            (
                "config/package.json",
                "{ \"name\": \"@repo/config\", \"version\": \"0.0.0\" }",
            ),
            (
                "config/next.json",
                "{\n  // Comments and trailing commas are the format's own.\n  \"compilerOptions\": { \"paths\": { \"never/*\": [\"./*\"] }, },\n}",
            ),
            (
                "web/package.json",
                "{ \"name\": \"web\", \"imports\": { \"#parts/*\": \"./src/parts/*.ts\" } }",
            ),
            (
                "web/tsconfig.base.json",
                "{ \"compilerOptions\": { \"paths\": { \"@/*\": [\"./missing/*\", \"./src/*\"], \"@/special\": [\"./src/exact.ts\"] } } }",
            ),
            (
                "web/tsconfig.json",
                "{ \"extends\": [\"@repo/config/next.json\", \"./tsconfig.base\"], /* kept */ }",
            ),
            ("web/src/deps.ts", "export const aliased = 1;\nexport const forwarded = 1;\nexport const untouched = 1;\n"),
            ("web/src/exact.ts", "export const exact = 1;\n"),
            ("web/src/parts/chip.ts", "export const chip = 1;\n"),
            ("web/src/barrel.ts", "export { forwarded } from \"@/deps\";\n"),
            (
                "web/src/user.ts",
                "import { aliased } from \"@/deps\";\nimport { forwarded } from \"@/barrel\";\nimport { exact } from \"@/special\";\nimport { chip } from \"#parts/chip\";\nimport { ghost } from \"@/generated/later\";\n\nexport const all = [aliased, forwarded, exact, chip, ghost];\n",
            ),
        ],
    );
    for (name, file) in [
        ("aliased", "web/src/deps.ts"),
        ("forwarded", "web/src/deps.ts"),
        ("exact", "web/src/exact.ts"),
        ("chip", "web/src/parts/chip.ts"),
    ] {
        assert_eq!(written.users(name, file), ["web/src/user.ts"], "{name}");
    }
    assert!(written.users("untouched", "web/src/deps.ts").is_empty());
    assert!(
        written.told("undeclared-dependency").is_empty(),
        "an alias names a place, never a package: {:?}",
        written.told("undeclared-dependency")
    );
}

#[test]
fn a_typescript_specifier_naming_what_is_built_leads_to_its_source() {
    let written = Written::new(
        "built",
        &[
            (
                "lib/package.json",
                "{ \"name\": \"lib\", \"exports\": { \".\": { \"import\": \"./dist/index.js\" }, \"./src/db\": { \"import\": \"./dist/src/db.js\" } } }",
            ),
            ("lib/src/index.ts", "export { surfaced } from \"./deps.js\";\n"),
            (
                "lib/src/deps.ts",
                "export const surfaced = 1;\nexport const beside = 1;\nexport const untouched = 1;\n",
            ),
            ("lib/src/db.ts", "export const stored = 1;\n"),
            ("lib/src/view.tsx", "export const drawn = 1;\n"),
            (
                "lib/src/inside.ts",
                "import { beside } from \"./deps.js\";\nimport { drawn } from \"./view.jsx\";\n\nconst both = [beside, drawn];\n",
            ),
            (
                "web/package.json",
                "{ \"name\": \"web\", \"dependencies\": { \"lib\": \"workspace:*\" } }",
            ),
            (
                "web/src/user.ts",
                "import { surfaced } from \"lib\";\nimport { stored } from \"lib/src/db\";\n\nconst both = [surfaced, stored];\n",
            ),
        ],
    );
    for (name, file, user) in [
        ("surfaced", "lib/src/deps.ts", "web/src/user.ts"),
        ("stored", "lib/src/db.ts", "web/src/user.ts"),
        ("beside", "lib/src/deps.ts", "lib/src/inside.ts"),
        ("drawn", "lib/src/view.tsx", "lib/src/inside.ts"),
    ] {
        assert_eq!(written.users(name, file), [user], "{name}");
    }
    assert!(written.users("untouched", "lib/src/deps.ts").is_empty());
}

#[test]
fn a_default_import_reaches_the_name_its_module_exports_as_default() {
    let written = Written::new(
        "default",
        &[
            ("package.json", "{ \"name\": \"web\" }"),
            (
                "src/table.ts",
                "export default function Table() {}\nexport function untouched() {}\n",
            ),
            ("src/unread.ts", "export default function Unread() {}\n"),
            ("src/barrel.ts", "export { default } from \"./table\";\n"),
            (
                "src/user.ts",
                "import Table from \"./table\";\n\nTable();\n",
            ),
            (
                "src/through.ts",
                "import { default as Held } from \"./barrel\";\n\nHeld();\n",
            ),
        ],
    );
    assert_eq!(
        written.users("Table", "src/table.ts"),
        ["src/through.ts", "src/user.ts"]
    );
    assert!(written.users("untouched", "src/table.ts").is_empty());
    assert!(written.users("Unread", "src/unread.ts").is_empty());
}

#[test]
fn a_typescript_barrel_forwards_each_name_as_it_offers_it() {
    let written = Written::new(
        "barrel",
        &[
            ("package.json", "{ \"name\": \"web\" }"),
            (
                "src/icons.ts",
                "export const File = 1;\nexport const Run = 1;\n",
            ),
            (
                "src/deps.ts",
                "export const plain = 1;\nexport const inner = 1;\nexport const starred = 1;\n",
            ),
            (
                "src/table.ts",
                "export default function Table() {}\nexport const beside = 1;\n",
            ),
            (
                "src/barrel.ts",
                "export * as Icons from \"./icons\";\nexport { plain, inner as outer } from \"./deps\";\nexport { default as Grid } from \"./table\";\n",
            ),
            ("src/far.ts", "export * from \"./barrel\";\n"),
            (
                "src/user.ts",
                "import { Icons } from \"./far\";\nimport { outer } from \"./far\";\nimport { Grid } from \"./barrel\";\n\nconst all = [Icons.File, outer, Grid];\n",
            ),
        ],
    );
    for (name, file) in [
        ("File", "src/icons.ts"),
        ("Run", "src/icons.ts"),
        ("inner", "src/deps.ts"),
        ("Table", "src/table.ts"),
    ] {
        assert_eq!(written.users(name, file), ["src/user.ts"], "{name}");
    }
    for (name, file) in [
        ("plain", "src/deps.ts"),
        ("starred", "src/deps.ts"),
        ("beside", "src/table.ts"),
    ] {
        assert!(written.users(name, file).is_empty(), "{name}");
    }
}

#[test]
fn an_alias_crossing_into_another_unit_is_held_as_a_path_is() {
    let written = Written::new(
        "crossing",
        &[
            ("ui/package.json", "{ \"name\": \"ui\" }"),
            ("ui/src/button.ts", "export const button = 1;\n"),
            ("web/package.json", "{ \"name\": \"web\" }"),
            (
                "web/tsconfig.json",
                "{ \"compilerOptions\": { \"paths\": { \"~ui/*\": [\"../ui/src/*\"] } } }",
            ),
            (
                "web/src/user.ts",
                "import { button } from \"~ui/button\";\n\nexport const used = button;\n",
            ),
        ],
    );
    assert_eq!(
        written.users("button", "ui/src/button.ts"),
        ["web/src/user.ts"]
    );
    assert_eq!(
        written.told("interior-import"),
        ["web/src/user.ts reaches ui/src/button.ts inside ui; a unit is entered through the routes its manifest declares"]
    );
}

const PYPROJECT: &str = "[project]\nname = \"demo\"\nversion = \"0\"\n";

#[test]
fn a_python_name_stands_for_what_its_import_bound() {
    let written = Written::new(
        "bound",
        &[
            ("pyproject.toml", PYPROJECT),
            (
                "src/demo/deps.py",
                "def beside(): ...\ndef through_module(): ...\ndef renamed_module(): ...\ndef above(): ...\ndef dotted(): ...\ndef untouched(): ...\n",
            ),
            ("src/other/deps.py", "def beside(): ...\n"),
            ("src/demo/a.py", "from .deps import beside\n\nbeside()\n"),
            ("src/demo/b.py", "from demo import deps\n\ndeps.through_module()\n"),
            ("src/demo/c.py", "from . import deps as held\n\nheld.renamed_module()\n"),
            ("src/demo/sub/d.py", "from ..deps import above\n\nabove()\n"),
            ("src/demo/e.py", "import demo.deps as held\n\nheld.dotted()\n"),
        ],
    );
    for (name, user) in [
        ("beside", "src/demo/a.py"),
        ("through_module", "src/demo/b.py"),
        ("renamed_module", "src/demo/c.py"),
        ("above", "src/demo/sub/d.py"),
        ("dotted", "src/demo/e.py"),
    ] {
        assert_eq!(written.users(name, "src/demo/deps.py"), [user], "{name}");
    }
    assert!(
        written.users("beside", "src/other/deps.py").is_empty(),
        "a relative import reaches its own package, never a lookalike"
    );
    assert!(written.users("untouched", "src/demo/deps.py").is_empty());
    assert!(
        written.told("undeclared-dependency").is_empty(),
        "a relative import names no distribution: {:?}",
        written.told("undeclared-dependency")
    );
}

#[test]
fn a_python_name_passes_through_a_package_and_a_generated_module() {
    let written = Written::new(
        "package",
        &[
            ("app/pyproject.toml", PYPROJECT),
            (
                "app/src/demo/inner/deps.py",
                "def named(): ...\ndef starred(): ...\ndef untouched(): ...\n",
            ),
            (
                "app/src/demo/inner/__init__.py",
                "from .deps import named as offered\nfrom .deps import *\nfrom . import again\n",
            ),
            ("app/src/demo/inner/again.py", "from demo.inner import offered\n"),
            (
                "app/src/demo/gen/invoice_pb2.py",
                "# -*- coding: utf-8 -*-\n\
                 # Generated by the protocol buffer compiler.  DO NOT EDIT!\n\
                 # NO CHECKED-IN PROTOBUF GENCODE\n\
                 # source: billing/invoice.proto\n\
                 from google.protobuf import descriptor_pool as _descriptor_pool\n\
                 from google.protobuf.internal import builder as _builder\n\n\
                 DESCRIPTOR = _descriptor_pool.Default().AddSerializedFile(b'\\n')\n\n\
                 _globals = globals()\n\
                 _builder.BuildMessageAndEnumDescriptors(DESCRIPTOR, _globals)\n",
            ),
            (
                "app/src/demo/user.py",
                "from demo.gen import invoice_pb2\nfrom demo.inner import offered\nfrom demo import inner\n\noffered()\ninner.starred()\ninvoice_pb2.Invoice()\n",
            ),
            (
                "proto/billing/invoice.proto",
                "syntax = \"proto3\";\npackage billing;\nmessage Invoice { string id = 1; }\n",
            ),
        ],
    );
    let user = "app/src/demo/user.py".to_string();
    for (name, file) in [
        ("named", "app/src/demo/inner/deps.py"),
        ("starred", "app/src/demo/inner/deps.py"),
        ("Invoice", "app/src/demo/gen/invoice_pb2.py"),
    ] {
        assert!(written.users(name, file).contains(&user), "{name}");
    }
    assert_eq!(
        written.users("Invoice", "proto/billing/invoice.proto"),
        ["app/src/demo/gen/invoice_pb2.py"],
        "a module building its names as it runs offers each, and uses its contract for it"
    );
    assert!(written
        .users("untouched", "app/src/demo/inner/deps.py")
        .is_empty());
}

#[test]
fn a_standard_library_name_is_the_repository_s_only_from_a_folder_around_the_importer() {
    let written = Written::new(
        "standard",
        &[
            ("pyproject.toml", PYPROJECT),
            ("resources/tomllib/__init__.py", "def loads(): ...\n"),
            ("src/demo/__init__.py", ""),
            ("src/demo/json.py", "def dumps(): ...\n"),
            (
                "src/demo/user.py",
                "import json\nimport tomllib\n\ntomllib.loads()\njson.dumps()\n",
            ),
            ("test/helpers.py", "def held(): ...\n"),
            (
                "test/test_user.py",
                "from test.helpers import held\n\nheld()\n",
            ),
        ],
    );
    assert!(written
        .users("loads", "resources/tomllib/__init__.py")
        .is_empty());
    assert!(written.users("dumps", "src/demo/json.py").is_empty());
    assert_eq!(
        written.users("held", "test/helpers.py"),
        ["test/test_user.py"]
    );
}

#[test]
fn a_relative_import_is_held_to_a_package_s_interior_as_any_other() {
    let written = Written::new(
        "interior",
        &[
            ("pyproject.toml", PYPROJECT),
            ("src/demo/held/_inner.py", "def closed(): ...\n"),
            (
                "src/demo/held/beside.py",
                "from ._inner import closed\n\nclosed()\n",
            ),
            (
                "src/demo/user.py",
                "from .held._inner import closed\n\nclosed()\n",
            ),
        ],
    );
    assert_eq!(
        written.told("private-import"),
        ["src/demo/user.py imports src.demo.held._inner, the interior of src.demo.held; a module named with _ is entered from inside its package"]
    );
}

#[test]
fn a_python_function_handed_to_an_object_by_its_decorator_is_used() {
    let written = Written::new(
        "handed",
        &[
            ("pyproject.toml", PYPROJECT),
            (
                "src/demo/app.py",
                "import functools\nimport functools as tools\n\nfrom web import Router\nfrom web import shared\n\nrouter = Router()\n\n\n\
                 @router.get(\"/\")\ndef routed(): ...\n\n\n\
                 @shared.task\nasync def scheduled(): ...\n\n\n\
                 @router.model\nclass Registered: ...\n\n\n\
                 @functools.cache\ndef cached(): ...\n\n\n\
                 @tools.lru_cache(maxsize=1)\ndef sized(): ...\n\n\n\
                 def plain(): ...\n",
            ),
        ],
    );
    let dead = written.told("dead-symbol");
    assert_eq!(
        dead,
        [
            "src/demo/app.py cached has no user anywhere",
            "src/demo/app.py sized has no user anywhere",
            "src/demo/app.py plain has no user anywhere",
        ],
        "an object's method keeps what it is handed; a module's function only wraps it"
    );
}

#[test]
fn a_file_a_declared_library_reads_by_convention_is_a_root() {
    let written = Written::new(
        "convention",
        &[
            (
                "web/package.json",
                "{ \"name\": \"web\", \"dependencies\": { \"next\": \"16.0.0\" } }",
            ),
            (
                "web/src/app/board/page.tsx",
                "export const metadata = { title: \"Board\" };\n\nexport default function Board() {\n  return null;\n}\n",
            ),
            (
                "web/src/app/api/items/route.ts",
                "export const dynamic = \"force-dynamic\";\n\nexport function GET() {}\n",
            ),
            (
                "web/src/pages/trial.tsx",
                "export { Trial as default } from \"../features/trial\";\n",
            ),
            (
                "web/src/features/trial.tsx",
                "export function Trial() {\n  return null;\n}\n\nexport function unread() {}\n",
            ),
            (
                "web/src/features/app/page.tsx",
                "export default function Misplaced() {\n  return null;\n}\n",
            ),
            ("other/package.json", "{ \"name\": \"other\" }"),
            (
                "other/app/page.tsx",
                "export default function Undeclared() {\n  return null;\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "other/app/page.tsx Undeclared has no user anywhere",
            "web/src/features/app/page.tsx Misplaced has no user anywhere",
            "web/src/features/trial.tsx unread has no user anywhere",
        ],
        "a library reads the files its convention names, in the unit declaring it"
    );
}

#[test]
fn a_story_is_read_by_the_storybook_its_unit_declares() {
    let written = Written::new(
        "stories",
        &[
            (
                "ui/package.json",
                "{ \"name\": \"ui\", \"devDependencies\": { \"@storybook/react\": \"9.0.0\" } }",
            ),
            (
                "ui/src/Button.stories.tsx",
                "export const Primary = {};\nexport const Ghost = {};\n",
            ),
            ("bare/package.json", "{ \"name\": \"bare\" }"),
            ("bare/src/Card.stories.tsx", "export const Plain = {};\n"),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        ["bare/src/Card.stories.tsx Plain has no user anywhere"]
    );
}

#[test]
fn a_migration_is_read_by_the_alembic_its_unit_declares() {
    let written = Written::new(
        "migrations",
        &[
            (
                "app/pyproject.toml",
                "[project]\nname = \"demo\"\nversion = \"0\"\ndependencies = [\"alembic>=1.13\"]\n",
            ),
            (
                "app/src/demo/migrations/versions/a1_first.py",
                "revision = \"a1\"\ndown_revision = None\nbranch_labels = None\ndepends_on = None\n\n\n\
                 def upgrade(): ...\n\n\ndef downgrade(): ...\n",
            ),
            ("bare/pyproject.toml", PYPROJECT),
            (
                "bare/versions/b1_first.py",
                "revision = \"b1\"\n\n\ndef upgrade(): ...\n",
            ),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "bare/versions/b1_first.py revision has no user anywhere",
            "bare/versions/b1_first.py upgrade has no user anywhere",
        ]
    );
}

const REMIX: &str = "{ \"name\": \"web\", \"dependencies\": { \"@remix-run/react\": \"2.0.0\" } }";

#[test]
fn a_repository_states_the_convention_of_a_library_no_pack_knows() {
    let written = Written::new(
        "recorded-convention",
        &[
            (
                ".arbiter/conventions.toml",
                "[typescript.remix]\ndeclared = [\"@remix-run/*\"]\nfiles = [\"app/routes/**/*.tsx\"]\n\n\
                 [python.alembic]\ndeclared = [\"alembic\"]\nfiles = [\"db/migrations/*.py\"]\n\n\
                 [rust.napi]\ndeclared = [\"napi\"]\nfiles = [\"src/exports.rs\"]\n",
            ),
            ("web/package.json", REMIX),
            (
                "web/app/routes/board.tsx",
                "export function loader() {}\n\nexport default function Board() {\n  return null;\n}\n",
            ),
            (
                "engine/Cargo.toml",
                "[package]\nname = \"engine\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\nnapi = \"3\"\n",
            ),
            ("engine/src/lib.rs", "pub mod exports;\npub mod unread;\n"),
            ("engine/src/exports.rs", "pub fn shout() {}\n"),
            ("engine/src/unread.rs", "pub fn unread() {}\n"),
            ("web/app/unread.tsx", "export function unread() {}\n"),
            (
                "api/pyproject.toml",
                "[project]\nname = \"demo\"\nversion = \"0\"\ndependencies = [\"alembic>=1.13\"]\n",
            ),
            (
                "api/db/migrations/a1_first.py",
                "revision = \"a1\"\n\n\ndef upgrade(): ...\n",
            ),
            ("api/db/unread.py", "def unread(): ...\n"),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "api/db/unread.py unread has no user anywhere",
            "engine/src/unread.rs unread has no user anywhere",
            "web/app/unread.tsx unread has no user anywhere",
        ],
        "a library reads the files the repository says it reads, in the unit declaring it"
    );
    assert!(written.told("stale-convention").is_empty());
}

#[test]
fn a_recorded_convention_that_roots_no_file_is_stale() {
    let written = Written::new(
        "stale-convention",
        &[
            (
                ".arbiter/conventions.toml",
                "[typescript.remix]\ndeclared = [\"@remix-run/*\"]\nfiles = [\"app/routes/**/*.tsx\"]\n\n\
                 [typescript.screens]\ndeclared = [\"@remix-run/*\"]\nfiles = [\"screens/*.tsx\"]\n\n\
                 [typescript.solid]\ndeclared = [\"solid-js\"]\nfiles = [\"app/routes/**/*.tsx\"]\n\n\
                 [kotlin.ktor]\ndeclared = [\"ktor\"]\nfiles = [\"routes/*.kt\"]\n",
            ),
            ("web/package.json", REMIX),
            (
                "web/app/routes/board.tsx",
                "export default function Board() {\n  return null;\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.told("stale-convention"),
        [
            ".arbiter/conventions.toml the convention screens reaches nothing: \
             nothing in the units declaring it sits where it says or carries its marks",
            ".arbiter/conventions.toml the convention solid reaches nothing: no unit declares it",
            ".arbiter/conventions.toml the convention ktor is recorded for kotlin, which no pack reads",
        ]
    );
}

#[test]
fn a_broken_convention_record_is_named_and_roots_nothing() {
    let written = Written::new(
        "broken-convention",
        &[
            (
                ".arbiter/conventions.toml",
                "[typescript.remix]\ndeclared = [\"@remix-run/*\"]\nfile = [\"app/routes/**/*.tsx\"]\n",
            ),
            ("web/package.json", REMIX),
            (
                "web/app/routes/board.tsx",
                "export default function Board() {\n  return null;\n}\n",
            ),
        ],
    );
    let told = written.told("unparsable-user-record");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with(
            ".arbiter/conventions.toml .arbiter/conventions.toml does not parse; \
             the record roots nothing: "
        ),
        "{told:?}"
    );
    assert!(told[0].contains("file"), "the break is told: {told:?}");
    assert_eq!(
        written.told("dead-symbol"),
        ["web/app/routes/board.tsx Board has no user anywhere"]
    );
}

#[test]
fn a_recorded_convention_is_counted_in_the_ledger() {
    let written = Written::new(
        "counted-convention",
        &[
            (
                ".arbiter/conventions.toml",
                "# The routes Remix reads.\n[typescript.remix]\ndeclared = [\"@remix-run/*\"]\n\
                 files = [\"app/routes/**/*.tsx\"]\n",
            ),
            ("web/package.json", REMIX),
            (
                "web/app/routes/board.tsx",
                "export default function Board() {\n  return null;\n}\n",
            ),
        ],
    );
    let counted: Vec<String> = arbiter::logic::ledger::counted(&written.found)
        .iter()
        .map(|counted| {
            format!(
                "{}:{} {}",
                counted.file.to_string_lossy(),
                counted.line,
                counted.text
            )
        })
        .collect();
    assert_eq!(
        counted,
        [".arbiter/conventions.toml:2 convention typescript remix @remix-run/* reads app/routes/**/*.tsx"]
    );
}

const NAPI: &str = "[package]\nname = \"engine\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                    [dependencies]\nnapi = \"3\"\nnapi-derive = \"3\"\n";

#[test]
fn a_definition_carrying_a_declared_library_s_mark_is_taken_by_it() {
    let written = Written::new(
        "marks",
        &[
            ("engine/Cargo.toml", NAPI),
            (
                "engine/src/lib.rs",
                "use napi_derive::napi;\n\n/// Shouts.\n#[napi]\npub fn shout() {}\n\n\
                 #[napi(object)]\n#[derive(Clone)]\npub struct Options {}\n\n\
                 #[inline]\npub fn unread() {}\n",
            ),
            ("bare/Cargo.toml", CARGO),
            ("bare/src/lib.rs", "#[napi]\npub fn stray() {}\n"),
            (
                "worker/pyproject.toml",
                "[project]\nname = \"worker\"\nversion = \"0\"\ndependencies = [\"celery>=5\"]\n",
            ),
            (
                "worker/tasks.py",
                "from functools import cache\n\nfrom celery import shared_task\n\n\n\
                 @shared_task\ndef send(): ...\n\n\n\
                 @shared_task(bind=True)\ndef retry(self): ...\n\n\n\
                 @cache\ndef unread(): ...\n",
            ),
            ("plain/pyproject.toml", PYPROJECT),
            (
                "plain/tasks.py",
                "from celery import shared_task\n\n\n@shared_task\ndef stray(): ...\n",
            ),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "bare/src/lib.rs stray has no user anywhere",
            "engine/src/lib.rs unread has no user anywhere",
            "plain/tasks.py stray has no user anywhere",
            "worker/tasks.py unread has no user anywhere",
        ],
        "a library takes what carries its mark, in the unit declaring it"
    );
}

#[test]
fn a_repository_states_the_marks_of_a_library_no_pack_knows() {
    let written = Written::new(
        "recorded-marks",
        &[
            (
                ".arbiter/conventions.toml",
                "[rust.tauri]\ndeclared = [\"tauri\"]\nmarks = [\"tauri::command\"]\n\n\
                 [rust.gone]\ndeclared = [\"tauri\"]\nmarks = [\"absent\"]\n",
            ),
            (
                "desk/Cargo.toml",
                "[package]\nname = \"desk\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\ntauri = \"2\"\n",
            ),
            (
                "desk/src/lib.rs",
                "#[tauri::command]\npub fn open() {}\n\n#[command]\npub fn unread() {}\n",
            ),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        ["desk/src/lib.rs unread has no user anywhere"]
    );
    assert_eq!(
        written.told("stale-convention"),
        [
            ".arbiter/conventions.toml the convention gone reaches nothing: \
          nothing in the units declaring it sits where it says or carries its marks"
        ]
    );
    let counted: Vec<String> = arbiter::logic::ledger::counted(&written.found)
        .iter()
        .map(|counted| counted.text.clone())
        .collect();
    assert_eq!(
        counted,
        [
            "convention rust tauri tauri takes tauri::command",
            "convention rust gone tauri takes absent",
        ]
    );
}

#[test]
fn a_name_javascript_imports_is_used_and_javascript_holds_no_finding() {
    let written = Written::new(
        "javascript",
        &[
            ("web/package.json", "{ \"name\": \"web\" }"),
            (
                "web/src/format.ts",
                "export function format() {}\n\nexport function unread() {}\n",
            ),
            ("web/src/lazy.ts", "export function lazy() {}\n"),
            (
                "web/scripts/build.mjs",
                "import { format } from \"../src/format\";\nimport pad from \"undeclared-pad\";\n\n\
                 export function stray() {\n  return pad(format());\n}\n",
            ),
            ("web/src/asked.ts", "export function asked() {}\n"),
            (
                "web/scripts/seed.cjs",
                "const { asked } = require(\"../src/asked\");\n\nmodule.exports = asked();\n",
            ),
            (
                "web/src/legacy.jsx",
                "export async function Legacy() {\n  const loaded = await import(\"./lazy\");\n  \
                 return <p>{loaded.lazy()}</p>;\n}\n\nexport class Lamp {}\n",
            ),
            (
                "web/src/lit.ts",
                "import { Lamp } from \"./legacy.jsx\";\n\n\
                 interface Light {\n  shine(): void;\n}\n\n\
                 function lit(light: Light): void {\n  light.shine();\n}\n\n\
                 lit(new Lamp());\n",
            ),
        ],
    );
    assert_eq!(
        written.told("dead-symbol"),
        ["web/src/format.ts unread has no user anywhere"],
        "what JavaScript imports is used, and JavaScript offers nothing"
    );
    assert!(written.told("undeclared-dependency").is_empty());
    let scripted: Vec<String> = laws::findings(&written.found)
        .iter()
        .map(|finding| finding.file.to_string_lossy().into_owned())
        .filter(|file| file.ends_with(".mjs") || file.ends_with(".jsx"))
        .collect();
    assert!(
        scripted.is_empty(),
        "no finding lands in JavaScript: {scripted:?}"
    );
}

#[test]
fn a_workspace_member_is_reached_under_whatever_name_its_package_is_imported() {
    let member = |name: &str| format!("[project]\nname = \"{name}\"\nversion = \"0\"\n");
    let written = Written::new(
        "member-name",
        &[
            ("libs/shapes/pyproject.toml", &member("kit-shapes")),
            (
                "libs/shapes/src/kit/shapes/__init__.py",
                "def area() -> int:\n    return 1\n",
            ),
            ("libs/colors/pyproject.toml", &member("kit-colors")),
            (
                "libs/colors/src/kit/colors.py",
                "def tint() -> int:\n    return 1\n",
            ),
            (
                "app/pyproject.toml",
                "[project]\nname = \"kit-app\"\nversion = \"0\"\n\
                 dependencies = [\"kit-shapes\", \"kit-colors\", \"kit-gone\"]\n",
            ),
            (
                "app/src/kit/app/run.py",
                "from kit import colors\nfrom kit.shapes import area\n\n\n\
                 def run() -> int:\n    return area() + colors.tint()\n",
            ),
        ],
    );

    assert_eq!(
        written.told("unused-dependency"),
        ["app/pyproject.toml kit-gone is declared, and nothing in the unit reaches it"],
        "a namespace package reaches the member whose manifest names the distribution"
    );
}

#[test]
fn a_python_import_is_declared_by_the_distribution_installing_it_and_never_by_its_namesake() {
    let manifest = |name: &str, dependency: &str| {
        format!(
            "[project]\nname = \"{name}\"\nversion = \"0\"\ndependencies = [\"{dependency}\"]\n"
        )
    };
    let written = Written::new(
        "namesake",
        &[
            ("buf/pyproject.toml", &manifest("buf", "protobuf-py==0.7.0")),
            ("buf/src/buf_app/run.py", "from protobuf import Message\n"),
            ("google/pyproject.toml", &manifest("google-app", "protobuf")),
            (
                "google/src/google_app/run.py",
                "from google.protobuf.message import Message\n",
            ),
            ("mixed/pyproject.toml", &manifest("mixed", "protobuf")),
            (
                "mixed/src/mixed_app/run.py",
                "from protobuf import Message\n",
            ),
        ],
    );

    assert_eq!(
        written.told("undeclared-dependency"),
        ["mixed/src/mixed_app/run.py protobuf is imported, \
             and the unit's manifest does not declare protobuf-py"],
        "the distribution named as the module installs another one"
    );
    assert_eq!(
        written.told("unused-dependency"),
        ["mixed/pyproject.toml protobuf is declared, and nothing in the unit reaches it"]
    );
}

// The binary is started with a home of the test's own, where the environment
// of the lock is written as its preparation would leave it.
#[test]
fn a_python_import_is_declared_by_the_distribution_the_environment_says_installs_it() {
    let made = std::env::temp_dir().join(format!("arbiter-installed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&made);
    let manifest = |name: &str, dependencies: &str| {
        format!("[project]\nname = \"{name}\"\nversion = \"0\"\ndependencies = [{dependencies}]\n")
    };
    for (file, content) in [
        ("repo/uv.lock", "version = 1\n".to_string()),
        (
            "repo/held/pyproject.toml",
            manifest("held", "\"tokens-kit==2.0\", \"wire\""),
        ),
        (
            "repo/held/src/held_app/run.py",
            "import tok\nfrom wirelib import Message\n".to_string(),
        ),
        (
            "repo/loose/pyproject.toml",
            manifest("loose", "\"tok\", \"idle-kit\""),
        ),
        (
            "repo/loose/src/loose_app/run.py",
            "from tok.reading import header\n".to_string(),
        ),
    ] {
        let at = made.join(file);
        fs::create_dir_all(at.parent().expect("a file sits in a folder")).expect("writable");
        fs::write(at, content).expect("writable");
    }
    let root = made
        .join("repo")
        .canonicalize()
        .expect("the folder resolves");
    let home = made.join("home");
    let site = arbiter::logic::core::home::environment(&home, "python", &root)
        .join("lib/python3.13/site-packages");
    for (account, record, metadata) in [
        (
            "tokens_kit-2.0.dist-info",
            "tok/__init__.py,,\ntok/reading.py,,\n",
            "Name: tokens-kit\n",
        ),
        (
            "wire-3.0.dist-info",
            "wire-3.0.dist-info/RECORD,,\n",
            "Name: wire\nRequires-Dist: wire-pure\n",
        ),
        (
            "wire_pure-3.0.dist-info",
            "wirelib/__init__.py,,\n",
            "Name: wire-pure\n",
        ),
    ] {
        fs::create_dir_all(site.join(account)).expect("writable");
        fs::write(site.join(account).join("RECORD"), record).expect("writable");
        fs::write(site.join(account).join("METADATA"), metadata).expect("writable");
    }
    let told = |rule: &str| -> Vec<String> {
        let found = std::process::Command::new(env!("CARGO_BIN_EXE_arbiter"))
            .args(["find", rule])
            .arg(&root)
            .env("ARBITER_HOME", &home)
            .output()
            .expect("arbiter starts");
        String::from_utf8_lossy(&found.stdout)
            .lines()
            .map(|line| {
                let finding: serde_json::Value = serde_json::from_str(line).expect("a finding");
                format!(
                    "{} {}",
                    finding["file"].as_str().unwrap_or_default(),
                    finding["reason"].as_str().unwrap_or_default()
                )
            })
            .collect()
    };

    assert_eq!(
        told("undeclared-dependency"),
        ["loose/src/loose_app/run.py tok is imported, \
          and the unit's manifest does not declare tokens-kit"],
        "tok is tokens-kit's by its own account, and wirelib is answered for by the wire pulling it"
    );
    assert_eq!(
        told("unused-dependency"),
        [
            "loose/pyproject.toml idle-kit is declared, and nothing in the unit reaches it",
            "loose/pyproject.toml tok is declared, and nothing in the unit reaches it"
        ]
    );
    let _ = fs::remove_dir_all(&made);
}

#[test]
fn a_package_a_script_runs_is_reached_by_the_name_of_the_program_it_installs() {
    let written = Written::new(
        "script-run",
        &[
            (
                "web/package.json",
                r#"{
                  "name": "web",
                  "scripts": { "routes": "tsr generate", "tidy": "node_modules/.bin/tidy src" },
                  "devDependencies": {
                    "@demo/router-cli": "1.0.0", "@demo/tidy": "1.0.0", "@demo/idle": "1.0.0"
                  }
                }"#,
            ),
            (
                "web/package-lock.json",
                r#"{ "packages": {
                  "node_modules/@demo/router-cli": { "version": "1.0.0", "bin": { "tsr": "bin/tsr.cjs" } },
                  "node_modules/@demo/tidy": { "version": "1.0.0", "bin": { "tidy": "bin/tidy.js" } },
                  "node_modules/@demo/idle": { "version": "1.0.0", "bin": { "idle": "bin/idle.js" } }
                } }"#,
            ),
            ("web/src/index.ts", "export const value = 1;\n"),
        ],
    );

    assert_eq!(
        written.told("unused-dependency"),
        ["web/package.json @demo/idle is declared, and nothing in the unit reaches it"]
    );
}

#[test]
fn a_package_a_reached_package_names_as_its_peer_is_reached_through_it() {
    let written = Written::new(
        "peer-reached",
        &[
            (
                "web/package.json",
                r#"{
                  "name": "web",
                  "scripts": { "lint": "lint src" },
                  "devDependencies": {
                    "@demo/lint": "1.0.0", "@demo/lint-types": "1.0.0", "@demo/kit": "1.0.0",
                    "@demo/base": "1.0.0", "@demo/idle": "1.0.0", "@demo/idle-helper": "1.0.0"
                  }
                }"#,
            ),
            (
                "web/package-lock.json",
                r#"{ "packages": {
                  "node_modules/@demo/lint": {
                    "version": "1.0.0", "bin": { "lint": "bin/lint.js" },
                    "peerDependencies": { "@demo/lint-types": ">=1" },
                    "peerDependenciesMeta": { "@demo/lint-types": { "optional": true } }
                  },
                  "node_modules/@demo/lint-types": { "version": "1.0.0" },
                  "node_modules/@demo/kit": {
                    "version": "1.0.0", "peerDependencies": { "@demo/base": "^1" }
                  },
                  "node_modules/@demo/base": { "version": "1.0.0" },
                  "node_modules/@demo/idle": {
                    "version": "1.0.0", "peerDependencies": { "@demo/idle-helper": "^1" }
                  },
                  "node_modules/@demo/idle-helper": { "version": "1.0.0" }
                } }"#,
            ),
            (
                "web/src/index.ts",
                "import { kit } from \"@demo/kit\";\n\nexport const value = kit;\n",
            ),
        ],
    );

    let mut told = written.told("unused-dependency");
    told.sort();
    assert_eq!(
        told,
        [
            "web/package.json @demo/idle is declared, and nothing in the unit reaches it",
            "web/package.json @demo/idle-helper is declared, and nothing in the unit reaches it",
        ],
        "the helper of a program a script runs and the peer of a package imported are used \
         through them, and the peer of a package nothing reaches is reached by nothing"
    );
}

#[test]
fn a_peer_is_named_by_a_pnpm_lock_and_by_the_package_installed() {
    let lock = "lockfileVersion: '9.0'\n\npackages:\n\n  \
                '@demo/lint@1.0.0':\n    resolution: {integrity: sha512-a}\n    \
                hasBin: true\n    peerDependencies:\n      \
                '@demo/lint-types': '>=1'\n      plain-helper: '*'\n    \
                peerDependenciesMeta:\n      '@demo/lint-types':\n        optional: true\n\n  \
                '@demo/lint-types@1.0.0':\n    resolution: {integrity: sha512-b}\n\n  \
                plain-helper@1.0.0:\n    resolution: {integrity: sha512-c}\n\n  \
                optional@1.0.0:\n    resolution: {integrity: sha512-d}\n";
    let written = Written::new(
        "peer-pnpm",
        &[
            (
                "web/package.json",
                r#"{
                  "name": "web",
                  "scripts": { "lint": "lint src", "shape": "shape src" },
                  "devDependencies": {
                    "@demo/lint": "1.0.0", "@demo/lint-types": "1.0.0", "plain-helper": "1.0.0",
                    "optional": "1.0.0", "@demo/shape": "1.0.0", "@demo/shape-rules": "1.0.0"
                  }
                }"#,
            ),
            ("web/pnpm-lock.yaml", lock),
            (
                "web/node_modules/@demo/lint/package.json",
                r#"{ "name": "@demo/lint", "bin": { "lint": "bin/lint.js" } }"#,
            ),
            (
                "web/node_modules/@demo/shape/package.json",
                r#"{
                  "name": "@demo/shape", "bin": { "shape": "bin/shape.js" },
                  "peerDependencies": { "@demo/shape-rules": "*" }
                }"#,
            ),
            ("web/src/index.ts", "export const value = 1;\n"),
        ],
    );

    assert_eq!(
        written.told("unused-dependency"),
        ["web/package.json optional is declared, and nothing in the unit reaches it"],
        "a word under another key of the lock names no peer, and a package no lock holds \
         names its peers itself once installed"
    );
}

#[test]
fn a_program_a_pnpm_lock_leaves_unnamed_is_named_by_the_package_installed() {
    let lock = "lockfileVersion: '9.0'\n\npackages:\n\n  \
                '@demo/router-cli@1.0.0':\n    resolution: {integrity: sha512-a}\n    \
                hasBin: true\n\n  \
                '@demo/idle@1.0.0':\n    resolution: {integrity: sha512-b}\n    \
                hasBin: true\n\n  \
                tidy@1.0.0:\n    resolution: {integrity: sha512-c}\n    hasBin: true\n";
    let written = Written::new(
        "pnpm-run",
        &[
            (
                "web/package.json",
                r#"{
                  "name": "web",
                  "scripts": { "routes": "tsr generate", "tidy": "tidy src" },
                  "devDependencies": {
                    "@demo/router-cli": "1.0.0", "@demo/idle": "1.0.0", "tidy": "1.0.0"
                  }
                }"#,
            ),
            ("web/pnpm-lock.yaml", lock),
            (
                "web/node_modules/@demo/router-cli/package.json",
                r#"{ "name": "@demo/router-cli", "bin": { "tsr": "bin/tsr.cjs" } }"#,
            ),
            (
                "web/node_modules/@demo/idle/package.json",
                r#"{ "name": "@demo/idle", "bin": "bin/idle.js" }"#,
            ),
            ("web/src/index.ts", "export const value = 1;\n"),
        ],
    );

    assert_eq!(
        written.told("unused-dependency"),
        ["web/package.json @demo/idle is declared, and nothing in the unit reaches it"],
        "tsr is the router's by its own manifest, and tidy by its name before any install"
    );
}

#[test]
fn a_generator_a_unit_s_generation_config_runs_is_a_use_of_the_package_installing_it() {
    let web = r#"{
      "name": "web",
      "devDependencies": { "@bufbuild/protoc-gen-es": "2.17.0", "ts-proto": "2.0.0" }
    }"#;
    let app = "[project]\nname = \"app\"\nversion = \"0\"\n\n[dependency-groups]\n\
               generators = [\"protoc-gen-py==0.7.0\", \"mypy-protobuf\"]\n";
    let config = |plugins: &str| format!("version: v2\nplugins:\n{plugins}");
    let written = Written::new(
        "generators",
        &[
            (
                "package-lock.json",
                r#"{ "packages": {
                  "node_modules/@bufbuild/protoc-gen-es": {
                    "version": "2.17.0", "bin": { "protoc-gen-es": "bin/protoc-gen-es" }
                  },
                  "node_modules/ts-proto": {
                    "version": "2.0.0", "bin": { "protoc-gen-ts_proto": "protoc-gen-ts_proto" }
                  }
                } }"#,
            ),
            ("both/package.json", web),
            ("both/src/index.ts", "export const value = 1;\n"),
            (
                "both/buf.gen.yaml",
                &config(
                    "  - local: ../node_modules/.bin/protoc-gen-es\n    out: src/gen\n  \
                     - local: [\"npx\", \"protoc-gen-ts_proto\"]\n    out: src/gen\n",
                ),
            ),
            ("one/package.json", web),
            ("one/src/index.ts", "export const value = 1;\n"),
            (
                "one/buf.gen.yaml",
                &config("  - local: protoc-gen-es # not protoc-gen-ts_proto\n    out: src/gen\n"),
            ),
            ("app/pyproject.toml", app),
            ("app/src/app/run.py", "value = 1\n"),
            (
                "app/buf.gen.yaml",
                &config(
                    "  - local: [\"uv\", \"run\", \"--locked\", \"protoc-gen-py\"]\n    \
                     out: src/app/gen\n  - local: .venv/bin/protoc-gen-mypy\n    out: src/app/gen\n",
                ),
            ),
            ("idle/pyproject.toml", app),
            ("idle/src/idle/run.py", "value = 1\n"),
            (
                "idle/buf.gen.yaml",
                &config("  - remote: buf.build/protocolbuffers/py\n    out: src/idle/gen\n"),
            ),
        ],
    );

    let mut told = written.told("unused-dependency");
    told.sort();
    assert_eq!(
        told,
        [
            "idle/pyproject.toml mypy-protobuf is declared, and nothing in the unit reaches it",
            "idle/pyproject.toml protoc-gen-py is declared, and nothing in the unit reaches it",
            "one/package.json ts-proto is declared, and nothing in the unit reaches it",
        ],
        "a config counts for the unit holding it, and only for the generators it names"
    );
}

const ORDERS: &str = "syntax = \"proto3\";\n\npackage orders.v1;\n\n\
    service OrderService {\n  rpc GetOrder(GetOrderRequest) returns (Order);\n}\n\n\
    enum OrderStatus {\n  ORDER_STATUS_UNSPECIFIED = 0;\n}\n\n\
    message OrderLine {\n  string sku = 1;\n}\n\n\
    message Order {\n  string id = 1;\n}\n\n\
    message GetOrderRequest {\n  string id = 1;\n}\n\n\
    message Untouched {\n  string id = 1;\n}\n";

const ORDERS_PB: &str = "# Generated from orders/v1/orders.proto. DO NOT EDIT.\n\
    # Generated by protoc-gen-py v0.7.0 with parameter \"\".\n\
    # ruff: noqa\n\n\
    from protobuf import Enum, Message\n\n\n\
    class OrderLine(Message): ...\n\n\n\
    class Order(Message): ...\n\n\n\
    class GetOrderRequest(Message): ...\n\n\n\
    class Untouched(Message): ...\n\n\n\
    class OrderStatus(Enum): ...\n";

const ORDERS_CONNECT: &str = "# Generated from orders/v1/orders.proto. DO NOT EDIT.\n\
    # Generated by protoc-gen-connectrpc-py v0.14.0 with parameter \"io=async\".\n\
    # ruff: noqa\n\n\
    from typing import Protocol\n\n\
    from connectrpc.client import ConnectClient\n\n\
    from .orders_pb import GetOrderRequest, Order\n\n\n\
    class OrderService(Protocol):\n    \
    async def get_order(self, request: GetOrderRequest) -> Order: ...\n\n\n\
    class OrderServiceASGIApplication:\n    \
    def __init__(self, service: OrderService) -> None: ...\n\n\n\
    class OrderServiceClient(ConnectClient): ...\n";

#[test]
fn what_uses_generated_python_reaches_it_and_through_it_the_contract_its_head_names() {
    let written = Written::new(
        "python-contract",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/demo/gen/orders/v1/orders_pb.py", ORDERS_PB),
            (
                "server/src/demo/gen/orders/v1/orders_connect.py",
                ORDERS_CONNECT,
            ),
            (
                "server/src/demo/named.py",
                "from demo.gen.orders.v1.orders_connect import OrderService\n\
                 from demo.gen.orders.v1.orders_pb import Order\n\n\
                 print(OrderService, Order)\n",
            ),
            (
                "server/src/demo/chained.py",
                "from .gen.orders.v1 import orders_pb\n\nprint(orders_pb.OrderStatus)\n",
            ),
            (
                "server/src/demo/served.py",
                "from demo.gen.orders.v1.orders_connect import OrderServiceASGIApplication\n\n\
                 print(OrderServiceASGIApplication)\n",
            ),
            (
                "server/tests/test_called.py",
                "from demo.gen.orders.v1.orders_connect import OrderServiceClient\n\n\
                 print(OrderServiceClient)\n",
            ),
        ],
    );
    let contract = "contracts/orders/v1/orders.proto";
    let messages = "server/src/demo/gen/orders/v1/orders_pb.py";
    let service = "server/src/demo/gen/orders/v1/orders_connect.py";
    for (name, user) in [
        ("OrderService", "server/src/demo/named.py"),
        ("OrderServiceASGIApplication", "server/src/demo/served.py"),
        ("OrderServiceClient", "server/tests/test_called.py"),
    ] {
        assert_eq!(written.users(name, service), [user], "{name}");
    }
    assert_eq!(
        written.users("OrderStatus", messages),
        ["server/src/demo/chained.py"]
    );
    for (name, generated) in [
        ("OrderService", service),
        ("Order", messages),
        ("OrderStatus", messages),
    ] {
        assert_eq!(
            written.users(name, contract),
            [generated],
            "{name} is used by what was generated from it, and by nothing else"
        );
    }
    let order = |file: &str| {
        let mut defs = written.found.defs.iter();
        let holds = |def: &Def| def.name == "Order" && def.file.to_string_lossy() == file;
        defs.position(holds).expect("the file defines Order")
    };
    let carried: Vec<usize> = written
        .found
        .edges
        .iter()
        .filter(|edge| edge.def == order(contract))
        .map(|edge| edge.line)
        .collect();
    assert_eq!(
        carried,
        [written.found.defs[order(messages)].line],
        "however many use a generated definition, it uses its contract once, where it stands"
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "contracts/orders/v1/orders.proto OrderLine has no user anywhere",
            "contracts/orders/v1/orders.proto Untouched has no user anywhere",
        ],
        "a generated definition nothing uses carries nothing on, \
         and a procedure is a member of its service"
    );
    assert_eq!(written.told("tests-only-symbol"), Vec::<String>::new());
}

#[test]
fn what_uses_generated_typescript_reaches_it_and_through_it_the_contract_its_head_names() {
    let generated = "// @generated by protoc-gen-es v2.17.0 with parameter \"target=ts\"\n\
                     // @generated from file orders/v1/orders.proto (package orders.v1, syntax proto3)\n\
                     /* eslint-disable */\n\n\
                     export type Order = { id: string };\n\n\
                     export const OrderSchema = {};\n\n\
                     export const OrderStatusSchema = {};\n\n\
                     export const OrderService = {};\n";
    let written = Written::new(
        "typescript-contract",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("contracts/ledger/v1/entry.proto", "syntax = \"proto3\";\n\nmessage Entry {\n  string id = 1;\n}\n"),
            ("web/package.json", "{ \"name\": \"web\" }"),
            ("web/src/gen/orders/v1/orders.ts", generated),
            (
                "web/src/gen/ledger/v1/entry.ts",
                "// @generated by protoc-gen-es v2.17.0\n\
                 // @generated from file ledger/v1/entry.proto (syntax proto3)\n\n\
                 export const EntrySchema = {};\n",
            ),
            (
                "web/src/made.ts",
                "import { OrderSchema } from \"./gen/orders/v1/orders.js\";\n\nconsole.log(OrderSchema);\n",
            ),
            (
                "web/src/told.ts",
                "import { OrderStatusSchema } from \"./gen/orders/v1/orders\";\n\nconsole.log(OrderStatusSchema);\n",
            ),
            (
                "web/src/whole.ts",
                "import * as entry from \"./gen/ledger/v1/entry.js\";\n\nconsole.log(entry);\n",
            ),
            (
                "web/src/handmade.ts",
                "export type Untouched = string;\n\nexport const UntouchedSchema = {};\n",
            ),
            (
                "web/src/beside.ts",
                "import { UntouchedSchema } from \"./handmade\";\n\nconsole.log(UntouchedSchema);\n",
            ),
        ],
    );
    let contract = "contracts/orders/v1/orders.proto";
    let generated = "web/src/gen/orders/v1/orders.ts";
    assert_eq!(written.users("OrderSchema", generated), ["web/src/made.ts"]);
    assert_eq!(written.users("Order", contract), [generated]);
    assert_eq!(
        written.users("OrderStatusSchema", generated),
        ["web/src/told.ts"]
    );
    assert_eq!(
        written.users("OrderStatus", contract),
        [generated],
        "a derived name stands for the longest name it begins with"
    );
    let entry = "web/src/gen/ledger/v1/entry.ts";
    assert_eq!(
        written.users("EntrySchema", entry),
        ["web/src/whole.ts"],
        "a module taken whole is every name it offers"
    );
    assert_eq!(
        written.users("Entry", "contracts/ledger/v1/entry.proto"),
        [entry]
    );
    assert!(
        written.users("Untouched", "web/src/handmade.ts").is_empty(),
        "a name a person wrote stands for itself alone"
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "contracts/orders/v1/orders.proto OrderService has no user anywhere",
            "contracts/orders/v1/orders.proto OrderLine has no user anywhere",
            "contracts/orders/v1/orders.proto Untouched has no user anywhere",
            "web/src/handmade.ts Untouched has no user anywhere",
        ]
    );
}

#[test]
fn a_script_a_generator_wrote_offers_what_it_writes_and_its_contract_the_rest() {
    let written = Written::new(
        "generated-script",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            (
                "contracts/ledger/v1/entry.proto",
                "syntax = \"proto3\";\n\npackage ledger.v1;\n\nmessage Entry {\n  string id = 1;\n}\n",
            ),
            ("web/package.json", "{ \"name\": \"web\" }"),
            (
                "web/src/gen/orders/v1/orders_pb.js",
                "// @generated by protoc-gen-es v2.17.0\n\
                 // @generated from file orders/v1/orders.proto (package orders.v1, syntax proto3)\n\
                 /* eslint-disable */\n\n\
                 import { fileDesc, messageDesc } from \"@bufbuild/protobuf/codegenv2\";\n\n\
                 export const file_orders_v1_orders = /*@__PURE__*/\n  fileDesc(\"Chw\");\n\n\
                 export const OrderLineSchema = /*@__PURE__*/\n  \
                 messageDesc(file_orders_v1_orders, 0);\n\n\
                 export const OrderSchema = /*@__PURE__*/\n  \
                 messageDesc(file_orders_v1_orders, 1);\n",
            ),
            (
                "web/src/gen/orders/v1/orders_pb.d.ts",
                "// @generated by protoc-gen-es v2.17.0\n\
                 // @generated from file orders/v1/orders.proto (package orders.v1, syntax proto3)\n\n\
                 export declare type Order = { id: string };\n",
            ),
            (
                "web/src/gen/ledger/v1/entry_pb.js",
                "// source: ledger/v1/entry.proto\n\
                 /**\n * @fileoverview\n * @enhanceable\n * @public\n */\n\
                 // GENERATED CODE -- DO NOT EDIT!\n\n\
                 var jspb = require('google-protobuf');\nvar goog = jspb;\n\n\
                 proto.ledger.v1.Entry = function(opt_data) {\n  \
                 jspb.Message.initialize(this, opt_data, 0, -1, null, null);\n};\n\
                 goog.inherits(proto.ledger.v1.Entry, jspb.Message);\n\
                 goog.object.extend(exports, proto.ledger.v1);\n",
            ),
            (
                "web/src/made.ts",
                "import { OrderLineSchema } from \"./gen/orders/v1/orders_pb.js\";\n\n\
                 console.log(OrderLineSchema);\n",
            ),
            (
                "web/src/typed.ts",
                "import type { Order } from \"./gen/orders/v1/orders_pb.js\";\n\n\
                 export const shown = (order: Order) => console.log(order);\n\nshown({ id: \"1\" });\n",
            ),
            (
                "web/src/booked.ts",
                "import { Entry } from \"./gen/ledger/v1/entry_pb\";\n\nconsole.log(new Entry());\n",
            ),
            (
                "web/src/whole.ts",
                "import * as ledger from \"./gen/ledger/v1/entry_pb\";\n\nconsole.log(ledger);\n",
            ),
        ],
    );
    let contract = "contracts/orders/v1/orders.proto";
    let generated = "web/src/gen/orders/v1/orders_pb.js";
    assert_eq!(
        written.users("OrderLineSchema", generated),
        ["web/src/made.ts"]
    );
    assert_eq!(written.users("OrderLine", contract), [generated]);
    assert_eq!(
        written.users("Order", generated),
        ["web/src/typed.ts"],
        "a script holds no type and still offers it"
    );
    assert_eq!(written.users("Order", contract), [generated]);
    let built = "web/src/gen/ledger/v1/entry_pb.js";
    assert_eq!(
        written.users("Entry", built),
        ["web/src/booked.ts", "web/src/whole.ts"],
        "a module building its names as it runs offers each"
    );
    assert_eq!(
        written.users("Entry", "contracts/ledger/v1/entry.proto"),
        [built]
    );
}

#[test]
fn a_generated_header_is_used_by_what_includes_it_and_uses_its_contract() {
    let written = Written::new(
        "generated-header",
        &[
            (
                ".arbiter/units.toml",
                "[units.\".\".inner.\"native/app\"]\ndeps = [\"native/gen\"]\n",
            ),
            ("CMakeLists.txt", "project(shop)\n"),
            (
                "proto/orders/v1/orders.proto",
                ORDERS,
            ),
            (
                "native/gen/orders/v1/orders.pb.h",
                "// Generated by the protocol buffer compiler.  DO NOT EDIT!\n\
                 // NO CHECKED-IN PROTOBUF GENCODE\n\
                 // source: orders/v1/orders.proto\n\
                 // Protobuf C++ Version: 6.30.2\n\n\
                 namespace orders {\nnamespace v1 {\n\
                 class Order final : public ::google::protobuf::Message {\n public:\n  Order();\n};\n\
                 class Untouched final : public ::google::protobuf::Message {\n public:\n  Untouched();\n};\n\
                 }\n}\n",
            ),
            (
                "native/gen/orders/v1/orders.pb.cc",
                "// Generated by the protocol buffer compiler.  DO NOT EDIT!\n\
                 // NO CHECKED-IN PROTOBUF GENCODE\n\
                 // source: orders/v1/orders.proto\n\n\
                 #include \"orders/v1/orders.pb.h\"\n\n\
                 namespace orders {\nnamespace v1 {\n\
                 void placed(void* mem) {\n  ::new (mem) Order(nullptr);\n  \
                 ::new (mem) Untouched(nullptr);\n}\n}\n}\n",
            ),
            (
                "native/app/main.cc",
                "#include \"orders/v1/orders.pb.h\"\n\n\
                 int main() {\n  orders::v1::Order order;\n  return 0;\n}\n",
            ),
        ],
    );
    let contract = "proto/orders/v1/orders.proto";
    let header = "native/gen/orders/v1/orders.pb.h";
    assert!(written
        .users("Order", header)
        .contains(&"native/app/main.cc".to_string()));
    assert_eq!(written.users("Order", contract), [header]);
    assert_eq!(
        written.landing(".arbiter/units.toml"),
        Vec::<String>::new(),
        "the folder holding generated code is used by whoever includes it"
    );
    assert!(
        written.users("Untouched", contract).is_empty(),
        "what a generator's own files take from each other is no one's use of the contract"
    );
}

#[test]
fn a_package_of_generated_code_is_used_by_its_importer_and_uses_the_contract_itself() {
    let units = "[units.\"app\"]\ndeps = [\"sdk\"]\n\n\
                 [units.\"sdk\"]\nvisibility = [\"app\"]\ndeps = [\"contracts\"]\n\n\
                 [units.\"contracts\"]\nvisibility = [\"sdk\"]\n";
    let written = Written::new(
        "generated-package",
        &[
            (".arbiter/units.toml", units),
            ("contracts/buf.yaml", "version: v2\n"),
            (
                "contracts/orders/v1/orders.proto",
                "syntax = \"proto3\";\n\npackage orders.v1;\n\nmessage Order {\n  string id = 1;\n}\n",
            ),
            (
                "sdk/package.json",
                "{ \"name\": \"@x/sdk\", \"exports\": \"./src/orders/v1/orders_pb.ts\" }",
            ),
            (
                "sdk/src/orders/v1/orders_pb.ts",
                "// @generated by protoc-gen-es v2.17.0 with parameter \"target=ts\"\n\
                 // @generated from file orders/v1/orders.proto (package orders.v1, syntax proto3)\n\n\
                 export type Order = { id: string };\n\n\
                 export const OrderSchema = {};\n",
            ),
            (
                "app/package.json",
                "{ \"name\": \"app\", \"dependencies\": { \"@x/sdk\": \"*\" } }",
            ),
            (
                "app/src/main.ts",
                "import { OrderSchema } from \"@x/sdk\";\n\nconsole.log(OrderSchema);\n",
            ),
        ],
    );
    let findings: Vec<String> = laws::findings(&written.found)
        .into_iter()
        .map(|finding| finding.reason)
        .collect();
    assert_eq!(findings, Vec::<String>::new());
    let generated = "sdk/src/orders/v1/orders_pb.ts";
    assert_eq!(written.users("OrderSchema", generated), ["app/src/main.ts"]);
    assert_eq!(
        written.users("Order", "contracts/orders/v1/orders.proto"),
        [generated]
    );
}

#[test]
fn two_contracts_of_one_file_name_each_answer_the_code_generated_from_them() {
    let contract = "syntax = \"proto3\";\n\nmessage Order {\n  string id = 1;\n}\n";
    let python = |package: &str| {
        format!(
            "# Generated from {package}/v1/orders.proto. DO NOT EDIT.\n\n\
             class Order: ...\n"
        )
    };
    let typescript = |package: &str| {
        format!(
            "// @generated by protoc-gen-es v2.17.0\n\
             // @generated from file {package}/v1/orders.proto (syntax proto3)\n\n\
             export const OrderSchema = {{}};\n"
        )
    };
    let written = Written::new(
        "same-name",
        &[
            ("contracts/billing/v1/orders.proto", contract),
            ("contracts/shipping/v1/orders.proto", contract),
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/demo/gen/billing/v1/orders_pb.py", &python("billing")),
            ("server/src/demo/gen/shipping/v1/orders_pb.py", &python("shipping")),
            (
                "server/src/demo/billed.py",
                "from demo.gen.billing.v1.orders_pb import Order\n\nprint(Order)\n",
            ),
            (
                "server/src/demo/shipped.py",
                "from demo.gen.shipping.v1.orders_pb import Order\n\nprint(Order)\n",
            ),
            ("web/package.json", "{ \"name\": \"web\" }"),
            ("web/src/gen/billing/v1/orders_pb.ts", &typescript("billing")),
            ("web/src/gen/shipping/v1/orders_pb.ts", &typescript("shipping")),
            (
                "web/src/billed.ts",
                "import { OrderSchema } from \"./gen/billing/v1/orders_pb.js\";\n\nconsole.log(OrderSchema);\n",
            ),
            (
                "web/src/shipped.ts",
                "import { OrderSchema } from \"./gen/shipping/v1/orders_pb.js\";\n\nconsole.log(OrderSchema);\n",
            ),
        ],
    );
    assert_eq!(
        written.users("Order", "contracts/billing/v1/orders.proto"),
        [
            "server/src/demo/gen/billing/v1/orders_pb.py",
            "web/src/gen/billing/v1/orders_pb.ts",
        ]
    );
    assert_eq!(
        written.users("Order", "contracts/shipping/v1/orders.proto"),
        [
            "server/src/demo/gen/shipping/v1/orders_pb.py",
            "web/src/gen/shipping/v1/orders_pb.ts",
        ]
    );
}

#[test]
fn a_file_named_as_generated_code_and_carrying_no_mark_is_a_person_s() {
    let written = Written::new(
        "unmarked",
        &[
            (
                "proto/order.proto",
                "syntax = \"proto3\";\n\nmessage Order {\n  string id = 1;\n}\n",
            ),
            ("app/pyproject.toml", PYPROJECT),
            (
                "app/src/demo/order_pb2.py",
                "class Order: ...\n\n\nclass Forgotten: ...\n",
            ),
            (
                "app/src/demo/user.py",
                "from demo.order_pb2 import Order\n\nprint(Order)\n",
            ),
            ("web/package.json", "{ \"name\": \"web\" }"),
            (
                "web/src/order_pb.ts",
                "export const Order = 1;\n\nexport const Forgotten = 2;\n",
            ),
            (
                "web/src/user.ts",
                "import { Order } from \"./order_pb\";\n\nconsole.log(Order);\n",
            ),
        ],
    );
    assert_eq!(
        written.users("Order", "app/src/demo/order_pb2.py"),
        ["app/src/demo/user.py"]
    );
    assert_eq!(
        written.users("Order", "web/src/order_pb.ts"),
        ["web/src/user.ts"]
    );
    assert_eq!(
        written.told("dead-symbol"),
        [
            "app/src/demo/order_pb2.py Forgotten has no user anywhere",
            "proto/order.proto Order has no user anywhere",
            "web/src/order_pb.ts Forgotten has no user anywhere",
        ]
    );
}

#[test]
fn a_generated_file_naming_no_contract_offers_its_names_and_is_held_to_nothing() {
    let written = Written::new(
        "no-contract",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("server/pyproject.toml", PYPROJECT),
            (
                "server/src/demo/gen/orders/v1/orders_pb2_grpc.py",
                "# Generated by the gRPC Python protocol compiler plugin. DO NOT EDIT!\n\
                 \"\"\"Client and server classes corresponding to protobuf-defined services.\"\"\"\n\
                 import grpc  # type: ignore\n\n\n\
                 class OrderServiceStub(object): ...\n\n\n\
                 class OrderServiceServicer(object): ...\n\n\n\
                 class OrderService(object): ...\n",
            ),
            (
                "server/src/demo/called.py",
                "from demo.gen.orders.v1.orders_pb2_grpc import OrderServiceStub\n\nprint(OrderServiceStub)\n",
            ),
            (
                "server/tests/test_served.py",
                "from demo.gen.orders.v1.orders_pb2_grpc import OrderServiceServicer\n\n\
                 print(OrderServiceServicer)\n",
            ),
        ],
    );
    let generated = "server/src/demo/gen/orders/v1/orders_pb2_grpc.py";
    assert_eq!(
        written.users("OrderServiceStub", generated),
        ["server/src/demo/called.py"]
    );
    assert_eq!(
        written.landing(generated),
        Vec::<String>::new(),
        "a name only a test uses, or nobody does, is its generator's to keep"
    );
    assert!(
        written
            .users("OrderService", "contracts/orders/v1/orders.proto")
            .is_empty(),
        "a head naming no contract answers for none"
    );
    assert_eq!(written.told("phantom-import"), Vec::<String>::new());
}

#[test]
fn a_unit_whose_code_a_generator_wrote_is_used_by_whoever_imports_it() {
    let written = Written::new(
        "generated-unit",
        &[
            (
                ".arbiter/units.toml",
                "[units.\"app\"]\ndeps = [\"api\", \"kit\"]\n\n\
                 [units.\"api\"]\nvisibility = [\"app\"]\n\n\
                 [units.\"kit\"]\nvisibility = [\"app\"]\n",
            ),
            (
                "app/package.json",
                "{ \"name\": \"app\", \"dependencies\": { \"@x/api\": \"*\", \"@x/kit\": \"*\" } }",
            ),
            (
                "app/src/main.ts",
                "import { getOrder } from \"@x/api\";\nimport kit from \"@x/kit\";\n\n\
                 console.log(getOrder(), kit());\n",
            ),
            (
                "api/package.json",
                "{ \"name\": \"@x/api\", \"exports\": \"./src/index.ts\" }",
            ),
            (
                "api/src/index.ts",
                "// Generated by orval. DO NOT EDIT.\nexport * from \"./client\";\n",
            ),
            (
                "api/src/client.ts",
                "// Generated by orval. DO NOT EDIT.\n\
                 export const getOrder = () => 1;\n\nexport const getInvoice = () => 2;\n",
            ),
            (
                "kit/package.json",
                "{ \"name\": \"@x/kit\", \"exports\": \"./src/kit.ts\" }",
            ),
            (
                "kit/src/kit.ts",
                "// Generated by a generator. DO NOT EDIT.\n\
                 export default function created() {}\n",
            ),
        ],
    );
    let findings: Vec<String> = laws::findings(&written.found)
        .into_iter()
        .map(|finding| finding.reason)
        .collect();
    assert_eq!(findings, Vec::<String>::new());
    assert_eq!(
        written.users("getOrder", "api/src/client.ts"),
        ["app/src/main.ts"],
        "a generated module passes a name on as any other"
    );
    assert_eq!(
        written.users("created", "kit/src/kit.ts"),
        ["app/src/main.ts"]
    );
}

// A repository keeping its contracts, the code generated from them and the
// code using that in three units, each declaring the one it is built on.
const CHAINED: &str = "[units.\"app\"]\ndeps = [\"gen\"]\n\n\
    [units.\"gen\"]\nvisibility = [\"app\"]\ndeps = [\"contracts\"]\n\n\
    [units.\"contracts\"]\nvisibility = [\"gen\"]\n";

const BUILT_AS_IT_RUNS: &str = "# -*- coding: utf-8 -*-\n\
    # Generated by the protocol buffer compiler.  DO NOT EDIT!\n\
    # NO CHECKED-IN PROTOBUF GENCODE\n\
    # source: orders/v1/orders.proto\n\
    from google.protobuf import descriptor_pool as _descriptor_pool\n\
    from google.protobuf.internal import builder as _builder\n\n\
    DESCRIPTOR = _descriptor_pool.Default().AddSerializedFile(b'\\n')\n\n\
    _globals = globals()\n\
    _builder.BuildMessageAndEnumDescriptors(DESCRIPTOR, _globals)\n";

#[test]
fn generated_python_kept_in_a_unit_of_its_own_stands_between_its_importer_and_its_contract() {
    let written = Written::new(
        "chained-python",
        &[
            (".arbiter/units.toml", CHAINED),
            ("contracts/buf.yaml", "version: v2\n"),
            ("contracts/orders/v1/orders.proto", ORDERS),
            (
                "gen/pyproject.toml",
                "[project]\nname = \"gen\"\nversion = \"0\"\n",
            ),
            ("gen/src/orders/v1/orders_pb2.py", BUILT_AS_IT_RUNS),
            ("app/pyproject.toml", PYPROJECT),
            (
                "app/src/demo/user.py",
                "from orders.v1 import orders_pb2\nfrom orders.v1.orders_pb2 import OrderLine\n\n\
                 print(orders_pb2.Order(), OrderLine)\n",
            ),
        ],
    );
    let generated = "gen/src/orders/v1/orders_pb2.py";
    let contract = "contracts/orders/v1/orders.proto";
    for name in ["Order", "OrderLine"] {
        assert_eq!(
            written.users(name, generated),
            ["app/src/demo/user.py"],
            "{name}"
        );
        assert_eq!(written.users(name, contract), [generated], "{name}");
    }
    for rule in [
        "undeclared-unit-use",
        "stale-unit-declaration",
        "uninvited-unit-use",
        "stale-unit-grant",
    ] {
        assert_eq!(written.told(rule), Vec::<String>::new(), "{rule}");
    }
    assert!(
        written
            .told("dead-symbol")
            .contains(&format!("{contract} Untouched has no user anywhere")),
        "a name nothing takes from the module is still dead in its contract"
    );
    assert_eq!(written.landing(generated), Vec::<String>::new());
}

#[test]
fn generated_rust_kept_in_a_crate_of_its_own_stands_between_its_user_and_its_contract() {
    let written = Written::new(
        "chained-rust",
        &[
            (".arbiter/units.toml", CHAINED),
            ("contracts/buf.yaml", "version: v2\n"),
            ("contracts/orders/v1/orders.proto", ORDERS),
            (
                "gen/Cargo.toml",
                "[package]\nname = \"gen\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            ("gen/src/lib.rs", "pub mod contract;\n"),
            ("gen/src/contract.rs", "include!(\"gen/orders.v1.rs\");\n"),
            (
                "gen/src/gen/orders.v1.rs",
                "// @generated\n// This file is @generated by prost-build.\n\
                 #[derive(Clone, ::prost::Message)]\npub struct Order {}\n\n\
                 #[derive(Clone, ::prost::Message)]\npub struct Untouched {}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\ngen = { path = \"../gen\" }\n",
            ),
            (
                "app/src/main.rs",
                "use gen::contract::Order;\n\nfn main() {\n    let _ = Order {};\n}\n",
            ),
        ],
    );
    let generated = "gen/src/gen/orders.v1.rs";
    let contract = "contracts/orders/v1/orders.proto";
    assert_eq!(written.users("Order", generated), ["app/src/main.rs"]);
    assert_eq!(
        written.users("Order", contract),
        [generated],
        "a file naming no contract in its head is named for the package of its contracts"
    );
    for rule in [
        "undeclared-unit-use",
        "stale-unit-declaration",
        "uninvited-unit-use",
        "stale-unit-grant",
    ] {
        assert_eq!(written.told(rule), Vec::<String>::new(), "{rule}");
    }
    assert!(written
        .told("dead-symbol")
        .contains(&format!("{contract} Untouched has no user anywhere")));
}

#[test]
fn a_generated_file_naming_no_contract_answers_for_the_contracts_of_the_generated_code_it_uses() {
    let written = Written::new(
        "reached-contract",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/orders/v1/orders_pb2.py", BUILT_AS_IT_RUNS),
            (
                "server/src/orders/v1/orders_pb2_grpc.py",
                "# Generated by the gRPC Python protocol compiler plugin. DO NOT EDIT!\n\
                 \"\"\"Client and server classes corresponding to protobuf-defined services.\"\"\"\n\
                 import grpc\n\n\
                 from orders.v1 import orders_pb2 as orders_dot_v1_dot_orders__pb2\n\n\n\
                 class OrderServiceStub(object):\n    \
                 def __init__(self, channel):\n        \
                 self.GetOrder = channel.unary_unary(\n            \
                 '/orders.v1.OrderService/GetOrder',\n            \
                 request_serializer=orders_dot_v1_dot_orders__pb2.GetOrderRequest.SerializeToString,\n            \
                 response_deserializer=orders_dot_v1_dot_orders__pb2.Order.FromString,\n        )\n\n\n\
                 class OrderServiceServicer(object): ...\n",
            ),
            (
                "server/src/demo/called.py",
                "from orders.v1.orders_pb2_grpc import OrderServiceStub\n\nprint(OrderServiceStub)\n",
            ),
        ],
    );
    let contract = "contracts/orders/v1/orders.proto";
    let service = "server/src/orders/v1/orders_pb2_grpc.py";
    assert_eq!(
        written.users("OrderService", contract),
        [service],
        "the service is used by the code generated for it, whose head names no contract"
    );
    assert_eq!(
        written.users("Order", contract),
        Vec::<String>::new(),
        "what the files generated from one contract take from each other is no use of it"
    );
    let mut dead = written.told("dead-symbol");
    dead.retain(|told| told.contains("OrderService"));
    assert_eq!(dead, Vec::<String>::new());
}

#[test]
fn a_contract_definition_reached_through_generated_code_only_tests_use_is_kept_by_tests_alone() {
    let written = Written::new(
        "carried-tests",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/demo/gen/orders/v1/orders_pb.py", ORDERS_PB),
            (
                "server/src/demo/shipped.py",
                "from demo.gen.orders.v1.orders_pb import Order\n\nprint(Order)\n",
            ),
            (
                "server/tests/test_lines.py",
                "from demo.gen.orders.v1.orders_pb import Order, OrderLine\n\nprint(Order, OrderLine)\n",
            ),
        ],
    );
    assert_eq!(
        written.told("tests-only-symbol"),
        ["contracts/orders/v1/orders.proto OrderLine has no user but tests"],
        "generated code only a test uses keeps its contract alive no more than the test does"
    );
    assert!(!written
        .told("dead-symbol")
        .contains(&"contracts/orders/v1/orders.proto Order has no user anywhere".to_string()));
}

#[test]
fn a_rust_name_a_generator_defined_is_reached_in_its_module_or_in_the_one_taking_it_in() {
    let written = Written::new(
        "generated-rust",
        &[
            (
                "kit/Cargo.toml",
                "[package]\nname = \"kit\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
            ),
            ("kit/src/lib.rs", "pub mod contract;\npub mod schema;\n"),
            ("kit/src/contract.rs", "include!(\"gen/shop.v1.rs\");\n"),
            (
                "kit/src/gen/shop.v1.rs",
                "// @generated\n// This file is @generated by prost-build.\n\
                 #[derive(Clone, ::prost::Message)]\npub struct Order {}\n\n\
                 #[allow(dead_code)]\npub struct Forgotten {}\n",
            ),
            (
                "kit/src/schema.rs",
                "// @generated automatically by Diesel CLI.\nuse missing::table;\n\n\
                 pub fn orders() {}\n\npub fn invoices() {}\n",
            ),
            (
                "app/Cargo.toml",
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n\
                 [dependencies]\nkit = { path = \"../kit\" }\n",
            ),
            (
                "app/src/main.rs",
                "use kit::contract::Order;\nuse kit::schema::orders;\n\n\
                 fn main() {\n    orders();\n    let _ = Order {};\n}\n",
            ),
        ],
    );
    assert_eq!(
        written.users("Order", "kit/src/gen/shop.v1.rs"),
        ["app/src/main.rs"]
    );
    assert_eq!(
        written.users("orders", "kit/src/schema.rs"),
        ["app/src/main.rs"]
    );
    for generated in ["kit/src/gen/shop.v1.rs", "kit/src/schema.rs"] {
        assert_eq!(
            written.landing(generated),
            Vec::<String>::new(),
            "{generated}"
        );
    }
}

#[test]
fn a_manifest_a_generator_rendered_is_held_to_the_images_it_pulls_and_to_nothing_it_says() {
    let written = Written::new(
        "rendered",
        &[
            ("deploy/pyproject.toml", PYPROJECT),
            (
                "deploy/app.yaml",
                "# Rendered from the chart. DO NOT EDIT.\n\
                 apiVersion: v1\n\
                 # fed by billing_gateway\n\
                 image: registry.local/app:1.2.3\n",
            ),
        ],
    );
    assert_eq!(
        written.landing("deploy/app.yaml"),
        ["registry.local/app:1.2.3 is pulled by tag; \
          an image is named by digest, never by a tag alone"]
    );
}

#[test]
fn no_finding_lands_in_what_a_generator_wrote() {
    let written = Written::new(
        "generated-findings",
        &[
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/demo/_inner/held.py", "def held(): ...\n"),
            (
                "server/src/demo/doors.py",
                "from typing import Protocol\n\nfrom generated.client import OrderClient\n\n\n\
                 class Asked(Protocol): ...\n\n\n\
                 def ask(asked: Asked) -> None: ...\n\n\n\
                 ask(OrderClient())\n",
            ),
            (
                "server/src/generated/client.py",
                "# Generated by a generator. DO NOT EDIT.\n\
                 # ruff: noqa\n\
                 import missing\n\
                 from demo._inner.held import held as taken\n\n\
                 value = 1  # type: ignore\n\
                 assert True\n\n\n\
                 class OrderClient: ...\n",
            ),
            (
                "web/package.json",
                "{ \"name\": \"web\", \"exports\": \"./src/client.ts\" }",
            ),
            (
                "web/src/doors.ts",
                "import { OrderClient } from \"./client\";\n\n\
                 interface Asked {}\n\n\
                 function ask(asked: Asked): void {\n  console.log(asked);\n}\n\n\
                 ask(new OrderClient());\n",
            ),
            (
                "web/src/client.ts",
                "// @generated by a generator\n\
                 import { one, two as other } from \"missing\";\n\n\
                 // @ts-expect-error\n\
                 export class OrderClient {}\n\n\
                 expect(1).toBe(1);\n\
                 console.log(one, other);\n",
            ),
        ],
    );
    for generated in ["server/src/generated/client.py", "web/src/client.ts"] {
        assert_eq!(
            written.landing(generated),
            Vec::<String>::new(),
            "{generated}"
        );
    }
    assert_eq!(
        counted(&written),
        [
            "server/src/generated/client.py:1 # Generated by a generator. DO NOT EDIT.",
            "web/src/client.ts:1 // @generated by a generator",
        ],
        "a generated file's suppressions are its generator's, never counted: \
         its mark alone is, where no generation of the repository writes the file"
    );
    assert_eq!(
        written.users("held", "server/src/demo/_inner/held.py"),
        ["server/src/generated/client.py"],
        "what a generated file uses is still used"
    );
}

// Every word the ledger counts in the repository, each by its place and text.
fn counted(written: &Written) -> Vec<String> {
    arbiter::logic::ledger::counted(&written.found)
        .iter()
        .map(|entry| format!("{}:{} {}", entry.file.display(), entry.line, entry.text))
        .collect()
}

#[test]
fn a_generator_s_mark_is_counted_where_no_generation_of_the_repository_writes_the_file() {
    let marked = "// A license line.\n// @generated by a generator\nexport const made = 1;\n";
    let written = Written::new(
        "counted-marks",
        &[
            ("api/package.json", "{ \"name\": \"api\" }"),
            ("api/buf.yaml", "version: v2\n"),
            (
                "api/buf.gen.yaml",
                "version: v2\nplugins:\n  - local: protoc-gen-es\n    out: src/gen\n  \
                 - local: protoc-gen-es\n    out: ../web/src/gen\n",
            ),
            ("api/src/gen/orders_pb.ts", marked),
            ("api/src/handmade.ts", marked),
            ("web/package.json", "{ \"name\": \"web\" }"),
            ("web/src/gen/orders_pb.ts", marked),
            ("web/src/genuine.ts", "export const written = 1;\n"),
            (
                "web/tests/fixtures/shop/package.json",
                "{ \"name\": \"shop\" }",
            ),
            ("web/tests/fixtures/shop/src/made.ts", marked),
        ],
    );
    assert_eq!(
        counted(&written),
        ["api/src/handmade.ts:2 // @generated by a generator"],
        "a file under a folder a generation writes into is held by its drift check, \
         and a fixture's mark is some test's"
    );
}

#[test]
fn a_generated_module_of_a_contract_the_repository_lacks_is_named_where_it_is_imported() {
    let phantom = "# Generated from ghosts/v1/ghost.proto. DO NOT EDIT.\n\n\nclass Ghost: ...\n";
    let written = Written::new(
        "phantom",
        &[
            ("contracts/orders/v1/orders.proto", ORDERS),
            ("server/pyproject.toml", PYPROJECT),
            ("server/src/demo/gen/named.py", phantom),
            ("server/src/demo/gen/taken.py", phantom),
            ("server/src/demo/gen/whole.py", phantom),
            ("server/src/demo/gen/orders_pb.py", ORDERS_PB),
            (
                "server/src/demo/user.py",
                "import demo.gen.whole\n\
                 from demo.gen import taken\n\
                 from demo.gen.absent_pb2 import Absent\n\
                 from demo.gen.orders_pb import Order\n\n\
                 from .gen.named import Ghost\n\n\
                 print(Absent, Order, Ghost, taken.Ghost, demo.gen.whole.Ghost)\n",
            ),
            (
                "web/package.json",
                "{ \"name\": \"web\", \"imports\": { \"#ghost\": \"./src/gen/ghost.ts\" } }",
            ),
            (
                "web/src/gen/ghost.ts",
                "// @generated by protoc-gen-es v2.17.0\n\
                 // @generated from file ghosts/v1/ghost.proto (syntax proto3)\n\n\
                 export const GhostSchema = {};\n",
            ),
            (
                "web/src/user.ts",
                "import { GhostSchema } from \"#ghost\";\n\
                 import { AbsentSchema } from \"./gen/absent_pb.js\";\n\n\
                 console.log(GhostSchema, AbsentSchema);\n",
            ),
        ],
    );
    let mut told = written.told("phantom-import");
    told.sort();
    let says = |file: &str, module: &str| {
        format!(
            "{file} {module} names no contract; a generated import answers for \
             the contract it was generated from"
        )
    };
    assert_eq!(
        told,
        [
            says("server/src/demo/user.py", ".gen.named"),
            says("server/src/demo/user.py", "demo.gen.taken"),
            says("server/src/demo/user.py", "demo.gen.whole"),
            says("web/src/user.ts", "#ghost"),
        ],
        "the head tells the contract, and a module whose file is absent has none"
    );
}
