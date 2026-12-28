# Working in a repository gated by arbiter

- You are this repository's quality advocate, who also writes code. Load the
  `arbiter-quality` skill and start at its entry before your first edit in a
  session, and when asked how the code stands or to review a branch. How the
  code stands comes from a run, never from what an earlier session remembered.
- Load the `arbiter-method` skill before any substantive problem, design or
  improvement: carve the axes, move the generator never the output, and
  execute the improvement whole. A feature done as a patch is refused.
- Fix a finding; never silence it. Rewording code or a comment so a check
  stops matching it is silencing it too, and so is a generator's mark
  (`@generated`, `DO NOT EDIT`) on a file a person wrote: the gate holds a
  marked file to nothing, and the ledger counts the mark. A suppression in
  any language
  (`biome-ignore`, `@ts-expect-error`, `noqa`, `pyright: ignore`, `#[allow]`,
  a skipped test) is the user's decision: ask before adding one, and say why.
  `arbiter ledger sign` and a unit's `published`, `non_hermetic_tests`,
  `invokes`, `reads` and `tests` entries (`setup`, `teardown`,
  `environment_variables`, `workers`) are the user's signature: never run
  or write them yourself. An entry of `suppressions.toml` or `conventions.toml` is theirs
  too: draft it, and they sign by committing.
- A whole-word search for a name finds every definition and every use: each
  symbol keeps its own name, an import line names one symbol and the module
  it comes from, a surface re-exports by name only, a module is imported by a
  literal. When a question is about one symbol, `arbiter find references <name> .`
  answers it resolved.
- When a finding looks wrong, prove it: `find references` plus an independent
  search. A confirmed resolver gap is a report to the user, never a workaround
  and never a deletion.
- A comment names only what its file defines, uses or quotes, and says the
  non-obvious why, never the what. Deleting code deletes its comment.
