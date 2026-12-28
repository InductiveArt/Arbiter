# Arbiter

One binary that gates a repository: the symbol graph resolved across its
languages and held to its laws, and each unit's tools pinned to one bar.
Agents work inside the gate; the user signs what it may not decide.

## Start

```
git clone https://github.com/InductiveArt/Arbiter && cd Arbiter
cargo install --path arbiter --frozen

arbiter adopt .   # install the agent layer under .claude/
arbiter gate .    # run the gate; the first run seeds .arbiter/'s decision files
arbiter           # the commands, one line each
```

The acts are `gate`, `adopt` and `ledger sign`; the reads - `find`
(findings by rule, references to a name, deps of a unit, clones), `ledger`,
`rules` - never write. Every finding names the law it breaks,
and the same word drills it: `arbiter rules <rule>` for the law,
`arbiter find <rule> .` for the instances.

The binary is self-contained; the machine still needs the toolchains the
repository's languages demand, and the gate names a missing one. Updating is
installing the next tag: arbiter is pinned like everything it pins.

A Linux machine that only runs the gate, a CI above all, builds nothing: each
tag's release carries the binary, for `x86_64` and `aarch64`, linked whole so
it runs whatever C library the machine holds.

```
curl -sSfL https://github.com/InductiveArt/Arbiter/releases/download/v0.0.17/arbiter-x86_64-unknown-linux-musl.tar.gz -o arbiter.tar.gz
echo "<the sha256 the release page shows>  arbiter.tar.gz" | sha256sum --check
tar -xzf arbiter.tar.gz -C /usr/local/bin
```

A CI gates warm when it keeps the store and arbiter's home from one run to
the next: a program is replayed only under the same arbiter and an unchanged
input cone, so a run starts what the change reaches and nothing else. The
store is kept whole, and anew by every run, so the key names the run and the
newest one before it is restored. On GitHub:

```
- uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
  with:
    path: |
      .arbiter/warm
      ~/.arbiter
    key: arbiter-${{ runner.os }}-${{ github.run_id }}-${{ github.run_attempt }}
    restore-keys: arbiter-${{ runner.os }}-
```

A release is main's doing. Main takes a change by pull request alone; the
request, then main once it is merged, is held to the gate by the arbiter it
builds, and a merge whose version no release holds yet is built, checked and
tagged by `.github/workflows/main.yml`: raising `version` in
`arbiter/Cargo.toml`, and in its lock, is the whole act.

## The build

```
cd arbiter && cargo build --frozen --release
```

The repository holds three projects, each a workspace of its own with its own
lock: `task_runner/`, which runs plans of tasks and is published for users
outside this repository; `program_runner/`, which starts one program where
the repository stands, with the toolchains arbiter provides; and `arbiter/`,
the gate, which builds on both at head, by path, as every project in the
repository builds on another. A check's result is kept under what a program
is run by, the first two and the file the binary starts in, digested when
arbiter is built: a build that changed none of it finds every result again.

The build is hermetic at the cargo grain: every third party's source lives
in the one `third_party/rust`, the root `.cargo/config.toml` that every
project inherits points the registry there, and `--frozen` makes a build
that would re-resolve or fetch fail instead of reaching out. The registry is provenance, not a build-time dependency; a
fresh clone builds with the network off. The walk never reads
`third_party/` - vendored bytes are read by builds, not by the laws.

What still runs at build time, declared: `serde_derive` on `proc-macro2`,
and the grammar crates' build scripts, which compile each vendored
`parser.c` through `cc`. The one ambient input left is therefore the
system C compiler and its headers (at vendoring: Apple clang 16.0.0); a
pinned sysroot is the cell's job, not this repository's.

The runner's contract is generated offline as well: `task_runner/buf.gen.yaml`
runs `protoc-gen-prost` and `protoc-gen-prost-serde` as one binary,
`generate-contract`, built from `third_party/rust` behind the `generate`
feature, never on a registry's servers. The full gate therefore runs on this
repository without the contract leaving the machine. Only that build runs
the build scripts of `rustix` and `getrandom`; no other build compiles them.

Vendoring covers every project in one pass, arbiter's lock holding all
`program_runner/` asks for, so each crate is copied once:

```
cargo vendor --manifest-path task_runner/Cargo.toml --sync arbiter/Cargo.toml third_party/rust
```

A crate two locks hold stays at one version. When a new dependency
resolves a shared crate to a newer version, pin it back to the other lock's
version before vendoring, or `third_party` carries both. Run that `cargo
update --precise` in a copy outside the repository, because inside it the
registry is the vendored folder. A second version is vendored only where a
requirement asks for it, as `itertools-0.14.0` sits beside `itertools` for
`prost-build`.

## The shape

- A language is a pack - typescript, python, rust, cpp, proto, infra. The
  core resolves one graph, holds it to the laws, and knows no language.
- `arbiter rules` prints what holds where and each rule's one-line law;
  `arbiter rules <rule>` prints one rule's stance in every language, with
  each never's why.
- Decisions live in `.arbiter/`: `units.toml`, `licenses.toml`,
  and the reference the signature records. The first gate seeds the
  toml files as comments; writing a real entry is the user's ruling, signed
  by committing. `last/` is the newest run's report and `warm/` the store;
  neither commits. The store knows a run by its program and its unit's
  input cone, never by where the repository stands: carried whole into
  another copy of the repository, it spares that copy every run it already
  holds.
- `arbiter ledger sign .` is the user's signature: suppressions and third
  parties recorded. What leaves afterwards without a new signature is a
  finding.

## For agents

`adopt` installs the rules file, the arbiter-quality skill and a session
hook: the entry protocol, each finding's expected fix, and what only the
user decides. The hook records the findings standing when a session starts
and blocks its stop on any new one, so a session leaves nothing it caused
and is never held by what stood before it. The skill is the agent layer's and refreshes with the binary, never
backwards: each adopted file's last line names the arbiter that wrote it,
and a stale binary is told to update instead of writing. A test holds the
skill to each command's own line, so the taught word cannot drift.
