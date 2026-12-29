// The whole grammar: each command with its one line, and in its call every
// option it takes. The bare call prints it, a test holds the skill to these
// exact sentences, and a call asking for an option not written here is
// refused before anything runs.
pub const COMMANDS: &[(&str, &str)] = &[
    (
        "gate [--fix] [--cold] [--no-tests] [--slots <n>]",
        "hold every law over the whole repository the path sits in and run each check whose result stands on a file at or under the path, every check where the path is the repository's own folder, and with --no-tests no unit's tests; a check it is not asked for is answered for by a stored result or left unasked, and the verdict counts those; each unit's tools in the environment its lock prepares, with toolchains arbiter provides itself; red names what stands between the code and clean",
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

// The options a command is taught with: each word of its calls that two
// dashes begin.
fn options(command: &str) -> Vec<&'static str> {
    COMMANDS
        .iter()
        .filter(|(call, _)| call.split_whitespace().next() == Some(command))
        .flat_map(|(call, _)| call.split_whitespace())
        .map(|word| word.trim_matches(['[', ']']))
        .filter(|word| word.starts_with("--"))
        .collect()
}

// The first option a call asks for that its command is not taught with, a
// call for help among them: a word the command would otherwise pass over,
// and run as if it had not been said.
pub fn untaught(arguments: &[String]) -> Option<&str> {
    let (command, words) = arguments.split_first()?;
    let taught = options(command);
    words
        .iter()
        .map(String::as_str)
        .find(|word| (word.starts_with("--") || *word == HELP_SHORT) && !taught.contains(word))
}

// The two ways a call asks for the grammar itself.
pub const HELP: &str = "--help";
pub const HELP_SHORT: &str = "-h";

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

#[cfg(test)]
mod tests {
    use super::untaught;

    fn call(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| word.to_string()).collect()
    }

    #[test]
    fn an_option_a_command_is_not_taught_with_is_untaught_and_a_taught_one_never() {
        assert_eq!(untaught(&call(&["gate", "--fix", "--cold", "."])), None);
        assert_eq!(untaught(&call(&["gate", "--slots", "7", "."])), None);
        assert_eq!(
            untaught(&call(&["gate", "--fixx", "."])),
            Some("--fixx"),
            "a misspelt option is no option of the command"
        );
        assert_eq!(untaught(&call(&["gate", ".", "--help"])), Some("--help"));
        assert_eq!(untaught(&call(&["gate", "-h"])), Some("-h"));
        assert_eq!(
            untaught(&call(&["find", "--cold", "."])),
            Some("--cold"),
            "an option belongs to the command taught with it, and to no other"
        );
        assert_eq!(untaught(&call(&["ledger", "sign", "."])), None);
        assert_eq!(untaught(&call(&[])), None);
    }
}
