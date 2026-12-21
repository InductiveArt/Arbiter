use std::fs;
use std::marker::PhantomData;
use std::path::Path;

use serde::de::DeserializeOwned;

use crate::domain::finding::Finding;

// A file the user writes and arbiter reads: where it sits, and what goes
// unread while it does not parse. Its form is the type it is read into,
// which holds the file to its keys and their types as it enters.
pub struct UserRecord<Form> {
    // The file, by its path from the repository's root.
    pub file: &'static str,
    unread: &'static str,
    form: PhantomData<fn() -> Form>,
}

// A record as it was read: its form, and the lines of its text.
pub struct Written<Form> {
    pub form: Form,
    pub lines: Lines,
}

// Where each line of a record's text starts, none where no record is
// written: what turns a place the parser gives into the line it is on.
pub struct Lines(Vec<usize>);

impl Lines {
    // The line a place of the text is on, counted from one.
    pub fn at(&self, place: usize) -> usize {
        self.0.partition_point(|start| *start <= place)
    }
}

// A record that does not read: the line the trouble is written on, none
// where the parser names no place, and what the parser says of it.
pub struct Broken {
    pub line: usize,
    pub reason: String,
}

impl<Form> UserRecord<Form> {
    pub const fn at(file: &'static str, unread: &'static str) -> UserRecord<Form> {
        UserRecord {
            file,
            unread,
            form: PhantomData,
        }
    }

    // The finding a record that does not read earns, as the check reading
    // it names it, at the line the trouble is written on.
    pub fn unparsable(&self, check: &str, broken: &Broken) -> Finding {
        let (file, unread) = (self.file, self.unread);
        Finding::by(
            check,
            Path::new(file),
            broken.line,
            "unparsable-user-record",
            format!("{file} does not parse; {unread}: {}", broken.reason),
        )
    }
}

impl<Form: DeserializeOwned + Default> UserRecord<Form> {
    // The record as written, held to its form as it enters: a key the form
    // does not know or a value of the wrong type breaks the read. No file
    // is a record stating nothing.
    pub fn read(&self, root: &Path) -> Result<Written<Form>, Broken> {
        let Ok(text) = fs::read_to_string(root.join(self.file)) else {
            return Ok(Written {
                form: Form::default(),
                lines: Lines(Vec::new()),
            });
        };
        let breaks = text.match_indices('\n').map(|(at, _)| at + 1);
        let lines = Lines([0].into_iter().chain(breaks).collect());
        match toml::from_str::<Form>(&text) {
            Ok(form) => Ok(Written { form, lines }),
            Err(error) => Err(Broken {
                line: error.span().map_or(0, |span| lines.at(span.start)),
                reason: error.message().to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::PathBuf;
    use std::process;

    use serde::Deserialize;
    use toml::Spanned;

    use super::UserRecord;

    #[derive(Default, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Guests {
        #[serde(default)]
        invited: Vec<Spanned<String>>,
    }

    const GUESTS: UserRecord<Guests> = UserRecord::at(".arbiter/guests.toml", "nobody is invited");

    fn written(name: &str, text: Option<&str>) -> PathBuf {
        let root = env::temp_dir().join(format!("arbiter-user-record-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".arbiter")).expect("the folder is writable");
        if let Some(text) = text {
            fs::write(root.join(GUESTS.file), text).expect("the folder is writable");
        }
        root
    }

    #[test]
    fn no_file_is_a_record_stating_nothing() {
        let root = written("absent", None);
        let read = GUESTS.read(&root);
        assert!(read.is_ok_and(|written| written.form.invited.is_empty()));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_record_of_its_form_is_read_with_the_line_of_each_place() {
        let root = written(
            "read",
            Some("# who comes\ninvited = [\n  \"ada\",\n  \"grace\",\n]\n"),
        );
        let read = GUESTS.read(&root).ok().expect("the record is of its form");
        let placed: Vec<(&str, usize)> = read
            .form
            .invited
            .iter()
            .map(|guest| (guest.get_ref().as_str(), read.lines.at(guest.span().start)))
            .collect();
        assert_eq!(placed, [("ada", 3), ("grace", 4)]);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_key_the_form_does_not_know_and_a_value_of_the_wrong_type_break_the_read_at_their_line() {
        for (text, line, said) in [
            ("# who comes\n\ninvitd = [\"ada\"]\n", 3, "invitd"),
            ("# who comes\ninvited = \"ada\"\n", 2, "expected a sequence"),
        ] {
            let root = written("broken", Some(text));
            let broken = GUESTS
                .read(&root)
                .err()
                .expect("the record breaks its form");
            assert_eq!(broken.line, line, "{}", broken.reason);
            assert!(broken.reason.contains(said), "{}", broken.reason);
            let finding = GUESTS.unparsable("guests", &broken);
            assert_eq!(finding.line, u32::try_from(line).ok());
            assert!(
                finding
                    .reason
                    .starts_with(".arbiter/guests.toml does not parse; nobody is invited: "),
                "{}",
                finding.reason
            );
            let _ = fs::remove_dir_all(&root);
        }
    }
}
