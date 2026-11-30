use std::path::PathBuf;

use crate::domain::diagnostic::Diagnostic;

// One annotation a tool printed as a GitHub workflow command, read whole:
// `::warning file=src/a.ts,line=2,title=rule::message`.
struct Annotation {
    level: String,
    file: Option<String>,
    line: Option<u32>,
    title: Option<String>,
    message: String,
}

// Each error or warning annotated against a file, told once; a notice is
// not one. A file is as the tool writes it: whole, or from the folder it ran
// in.
pub fn read_github_annotations(printed: &str) -> Vec<Diagnostic> {
    let mut diagnostics: Vec<Diagnostic> = printed
        .lines()
        .filter_map(annotation)
        .filter(|annotation| annotation.level == "error" || annotation.level == "warning")
        .filter_map(|annotation| {
            Some(Diagnostic {
                file: PathBuf::from(annotation.file?),
                line: annotation.line,
                code: annotation.title,
                message: annotation.message,
            })
        })
        .collect();
    diagnostics.sort();
    diagnostics.dedup();
    diagnostics
}

// What the tool printed for a person to read: each annotation as its file,
// line, title and message, every other line as printed.
pub fn rendered_annotations(printed: &str) -> String {
    printed
        .lines()
        .map(|line| match annotation(line) {
            None => format!("{line}\n"),
            Some(annotation) => {
                let place = match (annotation.file, annotation.line) {
                    (Some(file), Some(line)) => format!("{file}:{line}: "),
                    (Some(file), None) => format!("{file}: "),
                    (None, _) => String::new(),
                };
                let title = annotation
                    .title
                    .map(|title| format!("{title}: "))
                    .unwrap_or_default();
                format!(
                    "{place}{}: {title}{}\n",
                    annotation.level, annotation.message
                )
            }
        })
        .collect()
}

fn annotation(line: &str) -> Option<Annotation> {
    let command = line.strip_prefix("::")?;
    let (head, message) = command.split_once("::")?;
    let (level, properties) = head.split_once(' ').unwrap_or((head, ""));
    if !matches!(level, "error" | "warning" | "notice") {
        return None;
    }
    let mut annotation = Annotation {
        level: level.to_string(),
        file: None,
        line: None,
        title: None,
        message: unescaped(message, false),
    };
    for property in properties
        .split(',')
        .filter(|property| !property.is_empty())
    {
        let (key, value) = property.split_once('=')?;
        let value = unescaped(value, true);
        match key {
            "file" => annotation.file = Some(value),
            "line" => annotation.line = value.parse().ok(),
            "title" => annotation.title = Some(value),
            _ => {}
        }
    }
    Some(annotation)
}

// The text as written before GitHub's escaping: a percent, a carriage return
// and a line feed in a message, and also a colon and a comma in a property.
fn unescaped(text: &str, property: bool) -> String {
    let mut plain = text.replace("%0D", "\r").replace("%0A", "\n");
    if property {
        plain = plain.replace("%3A", ":").replace("%2C", ",");
    }
    plain.replace("%25", "%")
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::read_github_annotations;
    use super::rendered_annotations;
    use crate::domain::diagnostic::Diagnostic;

    const BIOME: &str = "::warning title=lint/style/useConst,file=/w/src/shell.ts,line=5,endLine=5,col=1,endColumn=4::This let declares a variable that is only assigned once.";
    const RUFF: &str = "::error title=ruff (F401),file=/w/src/a.py,line=1,col=8,endLine=1,endColumn=10::src/a.py:1:8: F401 `os` imported but unused%0A  help: Remove unused import: `os`";

    #[test]
    fn each_error_or_warning_against_a_file_is_one_diagnostic_titled_by_its_rule() {
        let printed = format!("{BIOME}\n{RUFF}\n");
        assert_eq!(
            read_github_annotations(&printed),
            [
                Diagnostic {
                    file: PathBuf::from("/w/src/a.py"),
                    line: Some(1),
                    code: Some("ruff (F401)".to_string()),
                    message: "src/a.py:1:8: F401 `os` imported but unused\n  help: Remove unused import: `os`".to_string(),
                },
                Diagnostic {
                    file: PathBuf::from("/w/src/shell.ts"),
                    line: Some(5),
                    code: Some("lint/style/useConst".to_string()),
                    message: "This let declares a variable that is only assigned once.".to_string(),
                },
            ]
        );
    }

    #[test]
    fn a_notice_a_line_that_is_no_annotation_and_one_against_no_file_are_no_diagnostic() {
        let printed = "::notice file=/w/a.ts,line=1::fine\nChecked 2 files\n::error ::no file\n";
        assert!(read_github_annotations(printed).is_empty());
    }

    #[test]
    fn a_property_is_unescaped_with_its_colons_and_commas_and_a_message_keeps_them_as_written() {
        let printed = "::error file=/w/a%2Cb%3A.ts,line=2,title=x%25y::50%25 done: a, b%0Dc";
        assert_eq!(
            read_github_annotations(printed),
            [Diagnostic {
                file: PathBuf::from("/w/a,b:.ts"),
                line: Some(2),
                code: Some("x%y".to_string()),
                message: "50% done: a, b\rc".to_string(),
            }]
        );
    }

    #[test]
    fn what_the_tool_printed_is_read_as_each_annotation_placed_and_every_other_line_as_is() {
        let printed = format!("{BIOME}\nChecked 2 files\n");
        assert_eq!(
            rendered_annotations(&printed),
            "/w/src/shell.ts:5: warning: lint/style/useConst: \
             This let declares a variable that is only assigned once.\nChecked 2 files\n"
        );
    }
}
