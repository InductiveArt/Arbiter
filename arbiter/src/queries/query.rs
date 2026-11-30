use std::process::ExitCode;

// A named question find answers: it parses its own arguments, does the work
// and reports.
pub struct Query {
    pub name: &'static str,
    pub line: &'static str,
    pub run: fn(&[String]) -> ExitCode,
}
