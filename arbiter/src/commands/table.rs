// The whole grammar: each command with its one line. The bare call prints it,
// and a test holds the skill to these exact sentences.
pub const COMMANDS: &[(&str, &str)] = &[
    (
        "gate [--fix] [--cold]",
        "run every check and every law over the whole repository the folder sits in, each unit's tools in the environment its lock prepares, with toolchains arbiter provides itself; red names what stands between the code and clean",
    ),
    (
        "find [rule]",
        "every tool-free finding, as JSON lines, in seconds; a rule names one law's instances",
    ),
    (
        "find references <name>",
        "every definition of a name and each resolved use",
    ),
    (
        "find deps [unit|path]",
        "what one unit stands on, declared against resolved; a folder or file at its own grain, its children drafted as units.toml entries; bare, the whole graph as mermaid",
    ),
    (
        "find clones",
        "structurally equal functions, largest first; a measure, never findings",
    ),
    (
        "ledger",
        "the signature's account: suppressions and third parties against the reference",
    ),
    (
        "ledger sign",
        "record today's account as the reference: the user's signature",
    ),
    (
        "rules [rule]",
        "the matrix in groups; a rule prints its law and whys, a group its laws",
    ),
    (
        "adopt",
        "install the agent layer; its files refresh with the binary, never backwards",
    ),
];

// The bare call teaches: the whole grammar, each command with its one line.
pub fn taught() {
    println!(
        "arbiter {} gates a repository: the resolved graph held to its laws, and each unit's pinned tools.",
        crate::logic::core::VERSION
    );
    println!();
    let width = COMMANDS
        .iter()
        .map(|(call, _)| call.len())
        .max()
        .unwrap_or(0);
    for (call, line) in COMMANDS {
        println!("  {call:width$}  {line}");
    }
    println!();
    println!("gate, adopt and ledger sign act; find, ledger and rules read and never write.");
    println!(
        "A command takes the folder last; missing, it runs here. \
         Exit: 0 clean, 1 findings, 2 no result — a broken machine, \
         a bad ask, or nothing to check."
    );
}
