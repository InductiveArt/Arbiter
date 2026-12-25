use std::collections::HashSet;

use crate::logic::core::prose;
use crate::logic::core::standing::Standing;
use crate::logic::core::violation::Kind;
use crate::logic::core::violation::Violation;

// One manifest read as text, unless it is a test's: in a Kubernetes document,
// each image it pulls by tag, whoever wrote it, since a rendered manifest
// pulls as any other; then, judged as source, each name a comment gives that
// nothing in it carries.
pub fn read(source: &str, standing: Standing) -> Option<Vec<Violation>> {
    if standing == Standing::Rooted {
        return None;
    }
    let mut violations = Vec::new();
    // A comment is read in any YAML; everything outside comments is the
    // body a named thing may stand in.
    let mut comments: Vec<(String, usize)> = Vec::new();
    let mut body = String::new();
    for (at, line) in source.lines().enumerate() {
        let split = line.char_indices().find(|(index, part)| {
            *part == '#' && (*index == 0 || line[..*index].ends_with([' ', '\t']))
        });
        match split {
            Some((index, _)) => {
                body.push_str(&line[..index]);
                comments.push((line[index..].to_string(), at + 1));
            }
            None => body.push_str(line),
        }
        body.push('\n');
    }
    let idents = HashSet::new();
    // Only a Kubernetes document names images; other YAML passes untouched.
    let kubernetes = source.contains("apiVersion:");
    for (at, line) in source.lines().enumerate().filter(|_| kubernetes) {
        let trimmed = line.trim_start().trim_start_matches("- ").trim_start();
        let Some(value) = trimmed.strip_prefix("image:") else {
            continue;
        };
        let image = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        // Nothing but a digest may follow the at sign, so one a template
        // fills in is a digest whatever its value.
        if image.is_empty() || image.contains("@sha256:") || image.contains("@{{") {
            continue;
        }
        let seen = Violation::at(at + 1, Kind::FloatingImage(image));
        violations.push(seen);
    }
    if standing.judged() {
        for (token, line) in prose::overreaches(&comments, &idents, &body) {
            let seen = Violation::at(line, Kind::CommentOverreach(token));
            violations.push(seen);
        }
    }
    Some(violations)
}
