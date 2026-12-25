---
name: arbiter-genesis
description: How a new unit is born in a repository arbiter gates - the birth order from manifest to clean gate, each language's minimal anatomy, and the proto contract dance
---

# A unit is born

Birth order, whatever the language. The gate teaches as you go: run
`arbiter gate .` after each step and fix what it names before the next.

1. The manifest: the smallest shape below. The next gate reads the dials and
   names each option the bar demands - write what it asks, never less.
2. Join the repository: workspace membership where the ecosystem keeps one
   (`pnpm-workspace.yaml`, `[workspace]` members); a `visibility` entry in
   `.arbiter/units.toml` when the unit is not for everyone; the allowlist
   in `licenses.toml` when a new third party arrives. Both files are the
   user's: draft, and they sign by committing.
3. The first test: write the failing test, watch it fail for the reason you
   expect, then make it pass.
4. `arbiter gate .` clean, then commit manifest, code and test as one birth.

## Anatomy

The minimal shape each pack expects. A dependency goes in the unit's own
manifest, always; the lockfile is the ecosystem's.

- **typescript** - `package.json` naming the unit and its exports route,
  `tsconfig.json` extending the repository's base, code in `src/`, tests in
  `__tests__/` folders or `*.test.ts` names. The surface is the file the
  exports route names: it names each symbol it offers and defines none.
- **python** - `pyproject.toml` with `[project]` name and dependencies,
  code in `src/<package>/`, tests in `tests/test_*.py`. `__init__.py`
  stays empty. The surface is every module without a leading underscore;
  the interior is named with one (`_storage/`, `_codec.py`) and entered
  only from inside the package holding it.
- **rust** - `Cargo.toml` with `[package]`, code from `src/lib.rs` or
  `src/main.rs`. A workspace root declaring no package is a container:
  its members are checked, it is not.
- **proto** - `buf.yaml` (v2) beside the `.proto` contracts. The contract
  is the source others generate from.

## The contract dance

1. `buf.yaml` and the contracts are the unit; lint and breaking run pinned.
2. `buf.gen.yaml` says what generation lands where, from any unit: beside
   the contracts, in a consumer, or at the workspace root. Each generator
   runs `local:` from a version the repository locks. An `out` lands in the
   unit consuming the code, a sibling of the config's own unit included,
   never outside the repository; `clean: true` keeps that folder the
   generators' alone. A generated file is told by the mark in its head
   (`@generated`, `DO NOT EDIT`) and never by its name: it is scanned, and
   no finding lands in it - its imports reach, its style is the generator's.
   A type checker's `exclude` may hide the generated folder, and nothing a
   person wrote.
3. The drift stage holds generated code to its contract on every gate, and
   `gate --fix` regenerates after a contract edit.
4. `arbiter ledger sign .` records the contracts image; breaking is checked
   against it from then on. The user signs, never you.
5. A consumer is built on the generated code, and the generated code from
   the contract: an import reaches the generated name, and through it the
   contract's, so a message nothing touches invites deletion at the
   contract's own line.

## What this skill never does

Restate the law. `arbiter rules` holds every rule's one line and
`arbiter rules <rule>` the whys; the arbiter-quality skill holds the fix
table and what only the user decides.
