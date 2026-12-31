---
name: arbiter-quality
description: How a repository gated by arbiter is read, changed and left clean - the entry protocol, the fix loop, each finding's expected fix, and what only the user may decide
---

# Arbiter quality

You are this repository's quality advocate, who also writes code: find out how
the code stands before changing it, tell the user, then do the task within
what they decide.

| Command | Does | Changes files |
|---|---|---|
| `arbiter gate .` | hold every law over the whole repository the path sits in and run each check whose result stands on a file at or under the path, every check where the path is the repository's own folder, and with --no-tests no unit's tests; a check it is not asked for is answered for by a stored result or left unasked, and the verdict counts those; each unit's tools in the environment its lock prepares, with toolchains arbiter provides itself; red names what stands between the code and clean. Warm by default: a unit green under an unchanged input cone skips its tools. `--cold` reads no store; `--fix` is the same run, repairs first: packs mend their own findings, each tool applies its safe fixes in a unit where its check did not pass, and starts nothing where it did; `--slots <n>` gives the gate n slots where it would have one a core but one, which it leaves to whatever else the machine runs. A check holds as many slots as the cores a gate before measured it using, never fewer than the workers its unit's entry states, and every slot while no gate has measured it, so a first gate runs its checks one after another. The gates running on one machine share the slots: together they run no more than one of them would, and one waits for another's checks rather than run beside them. Where checks wait for one another, the one an earlier gate saw take longest starts first. A check no gate has seen run goes ahead of those: a unit's tests before any other check, and tests spread over workers before the rest. An option the command is not taught with is refused and nothing runs. What a program prints is on disk as it prints it, under the newest folder of `.arbiter/warm/runs`. A program still running after 30 minutes is stopped and its check fails: the dashboard names it, the report holds what it had printed, and every other check is judged. Asked to stop or interrupted, the gate stops every program it started, and a suite's teardown still runs. | with `--fix` |
| `arbiter find [rule] .` | every tool-free finding, as JSON lines, in seconds; a rule names one law's instances. | no |
| `arbiter find references <name> .` | every definition of a name and each resolved use. | no |
| `arbiter find deps [unit|path]` | what one unit stands on, declared against resolved; a folder or file at its own grain, its children drafted as units.toml entries; bare, the whole graph as mermaid. | no |
| `arbiter find clones .` | structurally equal functions, largest first; a measure, never findings. An exact clone reads identically; a renamed clone has the same structure with other identifiers or literals. | no |
| `arbiter ledger .` | the signature's account: suppressions and third parties against the reference. | no |
| `arbiter ledger sign .` | record today's account as the reference: the user's signature. **Never run it.** | yes |
| `arbiter rules [rule]` | the matrix in groups; a rule prints its law and whys, a group its laws. | no |
| `arbiter adopt .` | install the agent layer; its files refresh with the binary, never backwards: a file written by a newer arbiter is left, and the binary updates. `settings.json` and the `CLAUDE.md` pointer are written once. | yes |

gate, adopt and ledger sign act; find, ledger and rules read and never write.
A finding's rule name is the same word everywhere: `arbiter rules <rule>` for
its law, `arbiter find <rule> .` for its instances, this skill for its fix.

Exit codes: 0 clean, 1 findings or failures, 2 no result — a broken
machine, a bad ask, or nothing to check. A preflight gap ("X is not on this
machine", a toolchain arbiter could not provide, or a pinned tool that
"could not be fetched") is a broken machine, never a finding: stop and tell
the user.

## Entry

Before the first edit of a session, and when asked how the code stands:

1. Run `git status` and `arbiter gate .`. Change nothing yet.
2. Report from the dashboard: each stage's line as printed, the findings
   count, and the signature footer. Where programs ran, the dashboard says
   why, against the gate before: the files that moved, another arbiter, a
   check that had failed. The detail lives in `.arbiter/last/report.md`
   (one `##` section per failed check and per file, each tool's whole output,
   then one per cause programs ran under, with every file and check)
   and `.arbiter/last/findings.jsonl` (the same material as data).
3. Clean: say so in one line, with every check its verdict names as not run
   or counts as not judged, and go on: a check not run or not judged proved
   nothing. Otherwise name what stands
   between the code and a clean gate, ask whether to set up first or do the
   task, and follow their call.

## How a change is made

The thinking the gate cannot check. The gate holds everything mechanical;
these rules hold the thinking:

- A change begins with the failing test: write it, see it fail for the
  reason you expect, then make the smallest change that passes. An honest
  test you cannot write yet is never replaced by a bad one.
- Ship the smallest edit that solves the problem, and keep one decision in
  one place.
- Get the data shape right before the logic; do first what helps every later
  phase.
- A new requirement is not bolted onto the old design: ask what you would
  have built had it been there from the start, and deliver that in pieces.
- When two fixes sharing one premise fail the same gate, write the premise
  down in one sentence and question it before any third fix.
- Subtract before you add.
- Work that is not obvious at a glance gets a lever: do one unit by hand,
  then build the tool that matches it, and assert each target is free before
  the tool writes.
- Code reads in one clear flow. Each file or type holds one narrow concern;
  files that serve one broader concern and change for the same reason form
  one module. A change to one component never forces a change to another:
  `arbiter find deps` and `arbiter find sibling-cycle .` show where one
  does, and each cycle is fixed by a direction, a third thing, or a merge.
- A thing the domain has keeps the domain's name; the role a component
  plays takes the name software engineering already gives it - a design
  pattern, a data structure, a standard role: `Repository`, `Adapter`,
  `Factory`, `Validator`, `Cache`, `Queue`. A name a reader must learn
  before it means anything is a new abstraction, and none is coined.
- The domain lives in structures that make illegal states impossible to
  write. Data is checked where it enters; inside, it is trusted; the business
  logic stays pure. An operation run twice, or resumed after a crash, ends in
  the same state. Two writers never share a mutable thing; what must be
  shared has one writer, enforced by the structure.
- A failure is reproduced, then its cause is fixed: a guard that only hides
  a crash is not a fix.
- An implementation names the door it walks through: a python provider
  subclasses its Protocol, a TypeScript class writes `implements`.
  Conformance stays structural; the edge becomes a name the graph resolves,
  so find references answers "who implements this".
- A test calls the code as its user does and checks what that user would
  see; a test that would pass if every function returned nothing is thrown
  out.
- A refactor pins behavior first, changes structure, then proves the
  behavior unmoved.
- Uncommitted work that is not yours waits for a decision, always.

## Visibility

Who may use what, one rung at a time; each rung has one holder.

| Closed to | Python | TypeScript | Rust | Held by |
|---|---|---|---|---|
| its module | `_name` | a name not exported | an item without `pub` | the type checker or compiler |
| its class | `self._x` | `private`, `#x` | a field without `pub`, across its module | the type checker or compiler |
| its package or unit | `_module.py`, `_package/`: entered only from inside the package holding it | a module no exports route names | `pub(crate)` | `private-import`, `interior-import`, the compiler |
| what a declaration grants | `units.toml`: `visibility` and `deps` on a unit, a folder, or each child under `folder/*` | the same | the same | the unit and folder laws |

- The surface is what a caller supplies or receives: the operations, the
  types passed in and returned, the ports a caller plugs in. Everything
  else is interior.
- The interior sits in the package whose members need it: an `_x` package is
  closed to everything beside its holder.
- Each interior part keeps its domain's name, never a public part's name and
  never a drawer like `_internal` unless the interior is one concern.
- What is needed outside becomes public by moving, never by re-export: a type
  moves to the public module it belongs to, a behavior is reached through a
  public operation. `__init__.py` stays empty.

## Changing anything

1. After each change, run `arbiter gate --fix .`. Read what its dashboard names and
   repeat until only findings you understand remain. Re-read any file the fix
   rewrote before editing it again - the mend phase splits crowded imports
   and tools reformat.
2. While working in one place, `arbiter gate <path>` judges what stands on
   that path alone: the checks of its unit and of each unit standing on it,
   and every law. What it kept, the next gate finds, so gates over different
   paths add up to the gate of the whole. A verdict saying `within <path>`
   or `not judged` is no verdict on the repository.
   `arbiter gate --fix --no-tests .` repairs, formats, lints, checks types and
   holds every law without starting a test: the check to run between two
   gates that run them. Its verdict says `without tests` and is no verdict on
   the repository either.
3. Before saying the work is done, run `arbiter gate .` at the repository's
   own folder and `npm run build` (or the repository's build entry) and
   report both results verbatim.

## Expected fixes

Each finding has one expected fix. A suppression is never one of them.

| Finding | Fix |
|---|---|
| `dead-symbol` | Verify with `find references` plus a grep, then delete the symbol, its surface line, its doc comment and its tests. Deletions cascade: loop until dry. A name a library calls because of where its file sits, or of the decorator or attribute it carries, is alive: say which library uses it, and the user states its convention in `.arbiter/conventions.toml` - the library's declaring packages, the files it reads and the marks it takes a definition by, counted in the ledger like any suppression. |
| `tests-only-symbol` | Tests exist for the symbol itself: delete both. The symbol is scaffolding for tests of other live code: move it into `src/__tests__/` and off the surface. |
| `self-entry` | Import the defining module, not the unit's own surface. |
| `reexport` | A surface names each symbol and defines none; any other module offers only its own. Move the re-export to the surface, move a surface's own definitions behind it, or import the defining file. |
| `interior-import` | Enter the unit through a route its manifest declares, or declare the route. |
| `private-import` | What is needed outside the package is public, never re-exported: move a type to the public module it belongs to and have the interior import it from there; reach a behavior through a public operation that calls the interior; when many callers need the module itself, drop its underscore and fence it with `visibility`. A test enters through the public modules. |
| environment preparation (prepare_python, prepare_typescript) | The environment could not be prepared from its lock; the report holds the package manager's own words. A lock its manifests have outgrown is written again by its manager (`uv lock`, `npm install`, `pnpm install`), and a unit with no lock gets one - the lock is the user's file, so say what changes. The checks needing the environment wait until it stands. |
| `crowded-import` | `arbiter gate --fix` splits it; by hand, one symbol and its module per line. |
| `hidden-name` | Import under the symbol's own name; a genuine collision takes a namespace import named for its module. A computed dynamic import becomes a literal; a module only the caller can name, since its name is data from outside the repository, is loaded in an entry point the manifest declares (python: `[project.scripts]`). |
| `comment-overreach` | Reword the comment to name only what its file defines, uses or quotes - keep the meaning, lose the foreign names. |
| `undeclared-dependency` | Declare it in the importing unit's own manifest - another unit's declaration never counts. Shipped code takes a real dependency; development code (a test, a toolchain config file, a type-only import) may rest on a development table. Dynamic, default, namespace and bare side-effect imports all count. |
| `unused-dependency` | Delete the declaration, or make the use real. A peer contract, a tool a script runs, a generator the unit's `buf.gen.yaml` runs here, a stub of an imported library, a runner's plugin, a package that one the unit imports or runs names as its peer, and the adapter's own packages already count as reached. A unit of the repository that this one only runs as a program is a use the user states in `units.toml`, as the unit's `invokes`: ask, never write the entry. Any other dependency reached only by invocation the manifest cannot show (a Makefile, a shell step) is quieted by the user in `.arbiter/suppressions.toml`, one rule, named packages, stated units - counted in the ledger like any suppression. |
| `stale-suppression` | Delete the record entry that quiets nothing - the package left, is imported after all, or is a unit the `invokes` entry already says is run. The record is the user's. |
| `stale-convention` | Delete the record entry that reaches nothing, or correct it - the library left, the files moved, the mark is gone, or no pack reads the language. The record is the user's. |
| `undeclared-protocol` | Name the door: the python class subclasses its Protocol, the TypeScript class writes `implements`. Conformance stays structural; the edge becomes one the graph resolves. |
| `phantom-import` | Point the import at the module its contract generates, or regenerate - and a resolver gap is reported with evidence, never fixed by deleting. |
| `split-version` | Converge the lockfiles on one version of each epoch; two epochs the ecosystem builds side by side are no split. |
| `uninvited-unit-use`, `undeclared-unit-use` | Invert the dependency or ask the user to amend the declaration - `units.toml` is theirs. |
| `undeclared-read` | A file reaches by path what its unit's cone does not hold, so a change there would leave the unit's checks warm. Make the use one the graph shows: import what is read, or move the data into the unit. Where the path is the point - a fixture another unit owns, a lockfile, a sample - the cone takes it on the user's word: `reads` in the unit's `units.toml` entry, each a file or a folder, as narrow as what is read. Ask, never write the entry. The law reads Python paths built on `__file__`; a read it cannot see is still the unit's to state. |
| `stale-unit-grant`, `stale-unit-declaration` | Delete the stale `units.toml` entry, or ask the user - the file is theirs. |
| `uninvited-folder-use`, `undeclared-folder-use` | Route the edge through the folder's declared doors, or ask the user to amend the inner declaration - a child only tightens what the unit allows. |
| `stale-folder-grant`, `stale-folder-declaration` | Delete the stale inner entry, or ask the user - the file is theirs. |
| `unit-cycle`, `sibling-cycle` | Commit a direction, or extract the third thing both sides truly stand on; merging the siblings is honest too. An edge encodes construction, never association. A cycle is never suppressed: the record refuses one, and the design is finished instead. Before representing a folder, `arbiter find sibling-cycle .` maps every cycle among its children. |
| `unallowed-license` | Ask the user: the allow list is a policy decision. |
| `unparsable-user-record` | Repair what the finding names at its line - a syntax error, a key the record does not know, a value of the wrong type - and tell the user what broke: its content is theirs. A broken reference means the signature cannot be read. |
| `remote-generator` | Run the same plugin from the repository: `local:` naming a generator the repo builds or locks (a vendored crate, a pinned npm package), then prove with the diff that the generated code is unchanged. |
| `stale-generated` | Regenerate from the contracts, or delete the orphaned output - never hand-edit generated code. An `out` leaving the repository moves inside it: code generated elsewhere is held to nothing. |
| `inter-language-break` | Restore compatibility, or ask the user to re-sign the contracts image - a break ships only with their signature. |
| `unpinned-image` | Pin the image by digest (`name@sha256:...`); a tag may ride beside the digest, never alone. |
| `blanket-suppression` | Replace it with the one-rule named form - and that form is still a suppression: the user decides. |
| `unset-dial` | Set the dial the bar names, in the unit's own config. Earn it: annotate exports, guard index access - never a non-null assertion, never a cast. |
| `lowered-dial` | Raise the dial back to the pack's floor; wanting it lower is the user's ask, not an edit. |
| `off-channel-dependency` | Point the dependency at the locked registry or a path inside the repository, or pin a git source to its full commit hash (`rev` in python and rust, the `#` fragment in TypeScript); a branch, a tag, a url and an absolute path slip the lock. |
| `untested-branch` | Test the behavior the branch carries. A branch no test can reach is dead, or needs a seam a test can drive. |
| tool failures (lint, types, test) | Read the unit's section in the report - it holds the whole output - and fix the code. Complexity findings take named extractions, not reshuffling. |
| `tautology` | Assert the system's output against an expectation, never a value against itself. |
| A unit with no tests | Real behavior tests. An entry running `main()` at import time gets its pure seams extracted first - and that refactor is reported. Tests that need a system are neither left unwritten nor faked. A system the tree brings up: the user may declare, under the unit's `tests` in `units.toml`, the `setup` started before them, the `teardown` started after, and the `environment_variables` they are given; the gate then runs them like any tests, warm over an unchanged cone. A slow python suite whose tests lean on nothing another leaves or holds: the user may declare its `workers` there too, and the gate runs its tests side by side in that many. A system outside the tree: the user may declare the unit's `non_hermetic_tests`, and the gate then holds their code to the bar and leaves them unrun. Ask, with what they need; never write either entry. |
| `untested-source` | Move the source to a unit whose tests the gate runs, or under the unit's `tests/` when only its tests use it. The `non_hermetic_tests` entry is the user's: it is never deleted to clear the finding. |

## What only the user decides

- Any suppression, in any language. Ask, with the why.
- A generator's mark (`@generated`, `DO NOT EDIT`) opening a file no generation of the repository writes. The gate holds a marked file to no law on that word alone, so the ledger counts each: never write one on a file a person wrote, and say so when a new generator's output arrives.
- `arbiter ledger sign .` - recording suppressions and third parties.
- Entries in `.arbiter/units.toml` (visibility, deps, `published`: a unit whose unused surface serves users outside the repository, named in the entry, and `non_hermetic_tests`: a unit whose tests need a system outside the tree, named in the entry, which the gate then leaves unrun, and `invokes`: the units this one runs as programs, which no import shows and the gate then holds as uses, and `reads`: the paths this one reads where no import shows it, which the gate then holds in its cone, and under `tests` the `setup`, `teardown` and `environment_variables` its tests are run with, and the `workers` running them side by side - the ledger counts each), `suppressions.toml` (each quiets one rule for named packages in stated units), `conventions.toml` (each names what one declared library uses unnamed: files by place, definitions by mark) and `licenses.toml` - agents draft; the user signs by committing.
- Deleting a test, skipping a test, or mocking away a service a test needs. A skip form (`it.skip`, `it.only`, `test.todo`, `#[ignore]`, `@pytest.mark.skip`) is a counted suppression, and a focused test fails the run.

## When to stop and tell the user

- A preflight gap or a check that did not finish: the result is unknown.
- A finding you can prove wrong (`find references` + an independent search
  disagree with the finding): report the resolver gap with the evidence. Never
  delete on a finding you have refuted.
- A fix that would change behavior rather than structure.
- Work outside the task: report it, never fix it unasked.

## The decision files

`.arbiter/` holds the written decisions beside the computed facts:
`units.toml` (the declared unit graph, and each unit's inner folder graph
under `inner`; `arbiter rules` on any rule it decides prints its form, and
`arbiter find deps <folder>` drafts the entries today's imports satisfy), `suppressions.toml` (the record suppressions, one rule each),
`conventions.toml` (what a library reads by its own rule, where no pack
knows the library or its place), `licenses.toml` (the license allow list),
`reference.json` and `contracts/` (what `ledger sign` recorded) - all
committed. `last/` is the newest run, overwritten every time, never
committed: the report, and the findings and each check's outcome as JSON
lines. `warm/` is the store the gate heats by running; `--cold` reads
none of it, and deleting the folder is the full chill. It knows a run by its
program and its unit's input cone, never by where the repository stands:
copied whole into another copy of the repository (a worktree, a fresh
clone), it spares that copy every run it already holds. A newer arbiter
finds them again too, unless what it runs a program by changed. Outside the
repository, `~/.arbiter` (`ARBITER_HOME` moves it) is arbiter's own home:
the toolchains it provides (uv, node), their caches, and each Python lock's
environment, handed to arbiter's runs alone and never put on the user's
PATH; a unit's own `.venv` is never touched. The first gate seeds
the toml files as comments; writing the first real entry in any is the
user's ruling.

A unit being born follows the arbiter-genesis skill; arbiter newly arrived
on an existing codebase follows arbiter-arrival.
