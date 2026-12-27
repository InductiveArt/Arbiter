use std::collections::BTreeMap;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::process;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::logic::core::digest::Digest;
use crate::logic::core::sha256;

// What each file read by a run before this one left, kept under what it was
// read from, so a file that has not changed is not read again. A reading is
// kept for the executable that made it alone: how a file is read is that
// executable's code, so another one reads every file anew. After a run only
// what it asked for is kept, so the file holds one repository's readings and
// never grows past them.
pub struct ReadingCache {
    executable: String,
    had: HashMap<String, String>,
    asked: BTreeMap<String, String>,
}

impl ReadingCache {
    // A cache holding nothing and keeping nothing.
    pub fn empty() -> Self {
        ReadingCache {
            executable: String::new(),
            had: HashMap::new(),
            asked: BTreeMap::new(),
        }
    }

    // Where a repository's readings are kept: in its store, which git never
    // carries and a full chill deletes.
    pub fn place(root: &Path) -> PathBuf {
        root.join(".arbiter").join("warm").join("readings")
    }

    // What the file keeps for the executable running: nothing where no file
    // is, where it does not read, or where another executable wrote it.
    pub fn kept_in(file: &Path) -> Self {
        let running = env::current_exe()
            .and_then(fs::read)
            .map(|bytes| sha256::hex(&bytes))
            .unwrap_or_default();
        ReadingCache::kept_for(file, running)
    }

    fn kept_for(file: &Path, executable: String) -> Self {
        let text = fs::read_to_string(file).unwrap_or_default();
        let mut lines = text.lines();
        let same = !executable.is_empty() && lines.next() == Some(executable.as_str());
        let had = lines
            .filter(|_| same)
            .filter_map(|line| line.split_once('\t'))
            .map(|(key, written)| (key.to_string(), written.to_string()))
            .collect();
        ReadingCache {
            executable,
            had,
            asked: BTreeMap::new(),
        }
    }

    // The key of what is computed from the parts given, each told apart
    // from the next.
    pub fn key(parts: &[&[u8]]) -> String {
        let mut digest = Digest::new();
        for part in parts {
            digest.eat(part);
            digest.eat(&[0]);
        }
        digest.hex()
    }

    // What the key stands for: as kept, or computed now and kept for the run
    // after this one. What is kept and no longer reads is computed again.
    pub fn of<T: Serialize + DeserializeOwned>(
        &mut self,
        key: String,
        computed: impl FnOnce() -> T,
    ) -> T {
        let kept = self.asked.remove(&key).or_else(|| self.had.remove(&key));
        if let Some(written) = kept {
            if let Ok(value) = serde_json::from_str(&written) {
                self.asked.insert(key, written);
                return value;
            }
        }
        let value = computed();
        if let Ok(written) = serde_json::to_string(&value) {
            self.asked.insert(key, written);
        }
        value
    }

    // Keeps what this run asked for in the file, in place of what it held:
    // written whole beside it, then moved over it, so a reader never meets
    // half a file.
    pub fn write(&self, file: &Path) -> io::Result<()> {
        if self.executable.is_empty() {
            return Ok(());
        }
        let mut text = format!("{}\n", self.executable);
        for (key, written) in &self.asked {
            text.push_str(key);
            text.push('\t');
            text.push_str(written);
            text.push('\n');
        }
        let beside = file.with_extension(process::id().to_string());
        fs::write(&beside, text)?;
        fs::rename(beside, file)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;
    use std::path::PathBuf;
    use std::process;

    use super::ReadingCache;

    fn file(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("arbiter-readings-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("the folder is made");
        folder.join("readings")
    }

    fn kept(file: &Path, executable: &str) -> ReadingCache {
        ReadingCache::kept_for(file, executable.to_string())
    }

    #[test]
    fn what_one_run_computed_is_handed_to_the_next_without_being_computed_again() {
        let file = file("handed");
        let mut first = kept(&file, "one");
        let key = ReadingCache::key(&[b"plain", b"a.txt", b"line one\nand\ta tab"]);
        let made: Vec<String> = first.of(key.clone(), || vec!["a\nb".to_string()]);
        first.write(&file).expect("the file is written");

        let mut second = kept(&file, "one");
        let found: Vec<String> = second.of(key, || panic!("computed again"));
        assert_eq!(found, made);
        let _ = fs::remove_dir_all(file.parent().expect("the file sits in a folder"));
    }

    #[test]
    fn another_executable_computes_everything_again() {
        let file = file("executable");
        let mut first = kept(&file, "one");
        let _: u32 = first.of("key".to_string(), || 1);
        first.write(&file).expect("the file is written");

        let mut other = kept(&file, "two");
        assert_eq!(other.of("key".to_string(), || 2), 2);
        let mut unknown = kept(&file, "");
        assert_eq!(unknown.of("key".to_string(), || 3), 3);
        unknown.write(&file).expect("nothing is written");
        let mut same = kept(&file, "one");
        assert_eq!(
            same.of("key".to_string(), || 4),
            1,
            "an executable that cannot tell itself keeps nothing"
        );
        let _ = fs::remove_dir_all(file.parent().expect("the file sits in a folder"));
    }

    #[test]
    fn a_run_keeps_only_what_it_asked_for() {
        let file = file("asked");
        let mut first = kept(&file, "one");
        let _: u32 = first.of("stays".to_string(), || 1);
        let _: u32 = first.of("goes".to_string(), || 2);
        first.write(&file).expect("the file is written");

        let mut second = kept(&file, "one");
        assert_eq!(second.of("stays".to_string(), || 10), 1);
        second.write(&file).expect("the file is written");

        let mut third = kept(&file, "one");
        assert_eq!(third.of("stays".to_string(), || 20), 1);
        assert_eq!(third.of("goes".to_string(), || 30), 30);
        let _ = fs::remove_dir_all(file.parent().expect("the file sits in a folder"));
    }

    #[test]
    fn what_is_kept_and_no_longer_reads_is_computed_again() {
        let file = file("unread");
        let mut first = kept(&file, "one");
        let _: String = first.of("key".to_string(), || "text".to_string());
        first.write(&file).expect("the file is written");

        let mut second = kept(&file, "one");
        assert_eq!(second.of("key".to_string(), || 7_u32), 7);
        assert_eq!(second.of("key".to_string(), || 8_u32), 7);
        let _ = fs::remove_dir_all(file.parent().expect("the file sits in a folder"));
    }

    #[test]
    fn a_key_tells_its_parts_apart() {
        assert_ne!(
            ReadingCache::key(&[b"ab", b"c"]),
            ReadingCache::key(&[b"a", b"bc"])
        );
    }
}
