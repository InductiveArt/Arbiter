use serde::Deserialize;
use serde::Serialize;

// A form the user's word takes: what the gate cannot see or prove for itself
// and takes because the user wrote it. The ledger counts each one written,
// so the signature covers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Word {
    // A directive in the code quieting one named rule.
    Directive,
    // An entry of the suppression record.
    SuppressionEntry,
    // An entry of the convention record.
    ConventionEntry,
    // A unit's users outside the repository.
    Published,
    // What a unit's tests need outside the tree.
    NonHermeticTests,
    // A unit another one runs as a program.
    Invokes,
}

// What a word does to the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WordKind {
    // A fact the resolver cannot see, taken as true: the laws then weigh it
    // like any fact they read themselves.
    Stated,
    // A finding left unmade or a check left unrun, the facts as they were.
    Waived,
}

impl Word {
    // Every form, for what must speak of each: a form left out here is
    // counted and never taught.
    pub const ALL: [Word; 6] = [
        Word::Directive,
        Word::SuppressionEntry,
        Word::ConventionEntry,
        Word::Published,
        Word::NonHermeticTests,
        Word::Invokes,
    ];

    pub fn kind(self) -> WordKind {
        match self {
            Word::ConventionEntry | Word::Published | Word::Invokes => WordKind::Stated,
            Word::Directive | Word::SuppressionEntry | Word::NonHermeticTests => WordKind::Waived,
        }
    }

    // The name the teaching gives the form, as the user writes or meets it.
    pub fn taught(self) -> &'static str {
        match self {
            Word::Directive => "suppression",
            Word::SuppressionEntry => "suppressions.toml",
            Word::ConventionEntry => "conventions.toml",
            Word::Published => "published",
            Word::NonHermeticTests => "non_hermetic_tests",
            Word::Invokes => "invokes",
        }
    }
}

impl WordKind {
    pub fn label(self) -> &'static str {
        match self {
            WordKind::Stated => "stated",
            WordKind::Waived => "waived",
        }
    }
}
