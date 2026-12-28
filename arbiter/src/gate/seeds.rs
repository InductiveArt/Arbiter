use std::fs;
use std::path::Path;

use crate::logic::core::allowlist::LICENSES;
use crate::logic::core::conventions;
use crate::logic::core::declarations::DECLARATIONS;
use crate::logic::core::subjects::SUPPRESSIONS;

const UNITS_SEED: &str = "\
# The unit graph, declared. The gate holds the resolved imports to this file
# one unit at a time: a unit absent here is unchecked, so adopt at your pace.
# `arbiter find deps <folder>` prints the entries today's imports satisfy;
# what is left to decide is what to take away.
#
# [units.\"libs/example\"]
# # Who may import this unit: exact paths, a folder and below as \"apps/*\", or \"*\".
# visibility = [\"apps/*\"]
# # The units this one uses, held both ways: using an undeclared unit is a
# # finding, and so is declaring one never used.
# deps = [\"libs/other\"]
# # Its surface serves users the repository cannot see, named here: no
# # symbol of the unit is dead for want of a user inside, and the ledger
# # counts the entry.
# published = \"the SDK our customers install\"
# # Its tests are not hermetic: they need what is named here, outside the
# # tree. The gate holds their code to the bar and runs none of the unit's
# # tests, so the unit holds tests alone, and the ledger counts the entry.
# non_hermetic_tests = \"the platform as its compose file brings it up\"
# # The units this one runs as programs, which no import shows. Running a
# # unit is using it: visibility, deps, the order of the units and what a
# # change reaches all hold the use, and the ledger counts the entry.
# invokes = [\"apps/tool\"]
# # The paths this unit reads where no import shows it: a file, or a folder
# # for every file under it, from the unit's folder, or from the repo root
# # after `//`. Each file there is held in the unit's cone, so a change to
# # one runs the unit's checks again, and the ledger counts the entry.
# reads = [\"//fixtures/tables\", \"//web/package-lock.json\"]
#
# [units.\"libs/example\".tests]
# # Its tests need a system the tree brings up. The setup is started before
# # them and the teardown after, whatever happened, each in the unit's
# # folder; the three are given the variables named here, and those the
# # setup writes as NAME=value lines to the file its
# # ARBITER_ENVIRONMENT_VARIABLES names; of the shell's own, only what
# # every program inherits reaches them. The tests stay warm over an
# # unchanged cone, so what the system is built from belongs in a unit this
# # one imports or invokes, or under a path it reads, and the ledger counts
# # each entry.
# setup = [\"docker\", \"compose\", \"up\", \"--build\", \"--wait\"]
# teardown = [\"docker\", \"compose\", \"down\", \"--volumes\"]
# environment_variables = { PLATFORM_URL = \"http://localhost:8080\" }
# # Its tests run side by side in this many workers, where the language's
# # test program runs them one after another: python today. That is sound
# # only where no test leans on what another leaves or holds, a file, a
# # port, a row; the gate cannot see it, so the ledger counts the entry.
# workers = 4
#
# [units.\"libs/example\".inner.\"src/api\"]
# # Inside the unit the same two consents apply to a folder or a file, and a
# # child only tightens what the unit allows. A path reads from the unit's
# # folder; `//` reaches from the repo root.
# visibility = [\"src/app/*\"]
# deps = [\"src/domain\", \"//libs/other\"]
#
# [units.\"libs/example\".inner.\"src/services/*\"]
# # A key ending in /* declares each child of the folder on its own: one
# # service entering another crosses a border like any outsider.
# visibility = [\"src/app\"]
#
# # A grant or dep nothing uses is a finding, except a pattern holding *:
# # it speaks for users still to come.
";

const SUPPRESSIONS_SEED: &str = "\
# Record suppressions. Each entry quiets unused-dependency for the packages it
# names, in the units it states, and is counted in the ledger like any
# suppression. A cycle is fixed, never recorded.
# An entry that quiets nothing is stale; a form wider than its named subjects
# is a blanket, refused and never recorded.
#
# [[suppression]]
# rule = \"unused-dependency\"
# language = \"python\"
# packages = [\"coverage\"]
# units = [\"*\"]
";

const LICENSES_SEED: &str = "\
# The licenses third parties may carry. Until an allow list is written here,
# no license policy exists; once written, every dependency whose license the
# list does not name is a finding. An empty list allows nothing.
#
# allow = [
#   \"MIT\",
#   \"Apache-2.0\",
# ]
";

const CONVENTIONS_SEED: &str = "\
# What a library uses by its own rule, where no pack knows the library or the
# repository configured the place. Each entry sits under its language and the
# library's name: the packages whose declaration brings the library into a
# unit, then what it uses there. The files it reads, from the unit's folder,
# are roots: the library calls what they offer, so nothing there is a dead
# symbol. In a pattern ** is any run of folders, * any run of characters in
# one name, and {a,b} either. The marks it takes a definition by are each a
# decorator or an attribute as written, its arguments left out. Each entry is
# counted in the ledger like any suppression, and one that reaches nothing is
# stale.
#
# [python.alembic]
# declared = [\"alembic\"]
# files = [\"db/migrations/*.py\"]
#
# [rust.tauri]
# declared = [\"tauri\"]
# marks = [\"tauri::command\"]
";

// Each decision file beside the seed that teaches its form.
const SEEDS: &[(&str, &str)] = &[
    (DECLARATIONS.file, UNITS_SEED),
    (LICENSES.file, LICENSES_SEED),
    (SUPPRESSIONS.file, SUPPRESSIONS_SEED),
    (conventions::RECORD.file, CONVENTIONS_SEED),
];

// The decision files, seeded as comments the first time the gate runs: an
// invitation that declares nothing, never overwritten once present.
pub fn seeded(root: &Path) {
    if fs::create_dir_all(root.join(".arbiter")).is_err() {
        return;
    }
    for (file, seed) in SEEDS {
        let path = root.join(file);
        if !path.exists() {
            let _ = fs::write(path, seed);
        }
    }
}

// A decision file's form, read from its seed: a seed is its prose, a bare
// `#`, then its example, and the form keeps the prose as comments and lifts
// the example out of them. A file seeded before the form grew still learns
// it from the binary.
pub fn form(file: &str) -> Option<String> {
    let (_, seed) = SEEDS.iter().find(|(seeded, _)| *seeded == file)?;
    let (prose, example) = seed.split_once("\n#\n")?;
    let lifted = example.lines().map(|line| {
        line.strip_prefix("# ")
            .unwrap_or(line.trim_start_matches('#'))
    });
    Some(
        prose
            .lines()
            .chain([""])
            .chain(lifted)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::process;

    use serde::de::DeserializeOwned;

    use super::form;
    use super::SEEDS;
    use crate::logic::core::allowlist::LICENSES;
    use crate::logic::core::conventions;
    use crate::logic::core::declarations::DECLARATIONS;
    use crate::logic::core::subjects::SUPPRESSIONS;
    use crate::logic::core::user_record::UserRecord;

    // Whether a record reads the example its seed teaches, written out as
    // a user following the seed would write it.
    fn reads_its_seed<Form: DeserializeOwned + Default>(record: &UserRecord<Form>) -> bool {
        let name = record.file.replace(['/', '.'], "-");
        let root = env::temp_dir().join(format!("arbiter-seed{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
        let taught = form(record.file).expect("every record is seeded");
        fs::write(root.join(record.file), taught).expect("the folder is writable");
        let read = record.read(&root).is_ok();
        let _ = fs::remove_dir_all(&root);
        read
    }

    #[test]
    fn every_record_reads_the_form_its_seed_teaches() {
        assert!(reads_its_seed(&DECLARATIONS));
        assert!(reads_its_seed(&LICENSES));
        assert!(reads_its_seed(&SUPPRESSIONS));
        assert!(reads_its_seed(&conventions::RECORD));
    }

    #[test]
    fn every_seed_s_form_is_the_toml_it_teaches() {
        for (file, _) in SEEDS {
            let taught = form(file).expect("every seeded file has a form");
            assert!(
                taught.parse::<toml::Value>().is_ok(),
                "{file} teaches a form that does not parse:\n{taught}"
            );
        }
        let units = form(".arbiter/units.toml")
            .and_then(|taught| taught.parse::<toml::Value>().ok())
            .expect("the unit graph's form parses");
        let inner = &units["units"]["libs/example"]["inner"];
        assert!(inner.get("src/api").is_some() && inner.get("src/services/*").is_some());
        assert_eq!(form(".arbiter/reference.json"), None);
    }
}
