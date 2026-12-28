use std::fs;
use std::path::Path;
use std::path::PathBuf;

// 128-bit FNV-1a, wide enough where the adversary is chance.
struct Digest(u128);

impl Digest {
    // Each part is led by its name and its length, so no two lists of parts
    // share a digest.
    fn eat(&mut self, name: &str, bytes: &[u8]) {
        let length = (bytes.len() as u64).to_be_bytes();
        for byte in name
            .bytes()
            .chain([0])
            .chain(length)
            .chain(bytes.iter().copied())
        {
            self.0 ^= u128::from(byte);
            self.0 = self.0.wrapping_mul(0x0000000001000000000000000000013b);
        }
    }
}

fn read(file: &Path) -> Result<Vec<u8>, String> {
    fs::read(file).map_err(|error| format!("{} does not read: {error}", file.display()))
}

// Every file under the folder, in the order of their paths.
fn files(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let unread = |error| format!("{} does not read: {error}", folder.display());
    let mut found = Vec::new();
    for entry in fs::read_dir(folder).map_err(unread)? {
        let path = entry.map_err(unread)?.path();
        if path.is_dir() {
            found.extend(files(&path)?);
        } else {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn named(block: &str) -> &str {
    block
        .lines()
        .find_map(|line| line.strip_prefix("name = \""))
        .and_then(|name| name.strip_suffix('"'))
        .unwrap_or_default()
}

// What a program is run by, as one digest, so a result is kept across every
// build that leaves it unchanged. The package is the one the binary is built
// from, by its folder and name; `run_by` names each package of the
// repository a program is run by, with its folder from the package's; and
// `compiled` tells the compiler and what it was asked. The digest holds what
// each such package is compiled from, its manifest, its build script and
// everything under its `src`; each third party the package's lock holds, by
// the version and checksum locked, whichever of them a program is run by;
// the file the binary starts in, which stands before every attempt; the
// package's manifest but its own version, for what it asks of the others;
// and the compiler. A package the lock holds from a folder is refused unless
// named, so none is linked in unread.
pub fn built_from(
    package: &Path,
    name: &str,
    run_by: &[(&str, &str)],
    compiled: &str,
) -> Result<String, String> {
    let mut digest = Digest(0x6c62272e07bb014262b821756295c58d);
    let lock = String::from_utf8_lossy(&read(&package.join("Cargo.lock"))?).into_owned();
    for block in lock.split("[[package]]").skip(1) {
        if block.lines().any(|line| line.starts_with("source = ")) {
            digest.eat("locked", block.as_bytes());
        } else if named(block) != name && run_by.iter().all(|(known, _)| *known != named(block)) {
            return Err(format!(
                "the lock holds {} from a folder, and what a program is run by does not name it",
                named(block)
            ));
        }
    }
    for (_, folder) in run_by {
        let folder = package.join(folder);
        let mut compiled_from = vec![folder.join("Cargo.toml")];
        compiled_from.extend(Some(folder.join("build.rs")).filter(|script| script.is_file()));
        compiled_from.extend(files(&folder.join("src"))?);
        for file in compiled_from {
            let told = file
                .strip_prefix(package)
                .unwrap_or(&file)
                .to_string_lossy();
            digest.eat(&told, &read(&file)?);
        }
    }
    digest.eat("src/main.rs", &read(&package.join("src/main.rs"))?);
    let manifest = String::from_utf8_lossy(&read(&package.join("Cargo.toml"))?).into_owned();
    for line in manifest
        .lines()
        .filter(|line| !line.starts_with("version = "))
    {
        digest.eat("Cargo.toml", line.as_bytes());
    }
    digest.eat("compiled", compiled.as_bytes());
    Ok(format!("{:032x}", digest.0))
}
