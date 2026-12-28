use crate::logic::core::git::locked_version;

// A package as a lockfile resolves it: its version, the programs it
// installs, and the packages it names as its peers.
struct Locked {
    name: String,
    version: String,
    programs: Vec<String>,
    peers: Vec<String>,
}

// The packages a lockfile resolves, each with its version.
pub fn locked(name: &str, text: &str) -> Vec<(String, String)> {
    packages(name, text)
        .into_iter()
        .map(|package| (package.name, package.version))
        .collect()
}

// The programs a lockfile's packages install, each with its package.
pub fn programs(name: &str, text: &str) -> Vec<(String, String)> {
    told(name, text, |package| package.programs)
}

// The peers a lockfile's packages name, each with the package naming it.
pub fn peers(name: &str, text: &str) -> Vec<(String, String)> {
    told(name, text, |package| package.peers)
}

// What each package of a lockfile tells, each with the package telling it.
fn told(name: &str, text: &str, tells: fn(Locked) -> Vec<String>) -> Vec<(String, String)> {
    packages(name, text)
        .into_iter()
        .flat_map(|package| {
            let name = package.name.clone();
            tells(package)
                .into_iter()
                .map(move |told| (told, name.clone()))
        })
        .collect()
}

// A lockfile read in its own format.
fn packages(name: &str, text: &str) -> Vec<Locked> {
    if name == "package-lock.json" {
        npm_packages(text)
    } else {
        pnpm_packages(text)
    }
}

// How far in a pnpm lock a peer of a package stands: under `packages:`, its
// package and that package's `peerDependencies:`.
const PNPM_PEER: usize = 6;

// pnpm writes YAML: under `packages:`, each key is name@version, quoted when
// scoped, any peer qualifiers in parentheses; older locks prefix a slash. A
// package from git has its address and commit for a version, which may hold
// an at sign of its own, so the name ends at the first one past a scope's.
// It says only that a package installs a program, and never its name: until
// the package is installed and says it, the program is taken to be named as
// the package, without the scope. A package's peers are the keys one step
// under its `peerDependencies:`.
fn pnpm_packages(text: &str) -> Vec<Locked> {
    let mut found: Vec<Locked> = Vec::new();
    let mut inside = false;
    let mut peers = false;
    for line in text.lines() {
        if !line.starts_with(' ') && !line.trim().is_empty() {
            inside = line.trim_end() == "packages:";
            continue;
        }
        if !inside {
            continue;
        }
        let depth = line.len() - line.trim_start().len();
        if peers && depth == PNPM_PEER {
            let peer = line.trim().split_once(':').map(|(peer, _)| peer);
            if let (Some(peer), Some(package)) = (peer, found.last_mut()) {
                package
                    .peers
                    .push(peer.trim_matches(['\'', '"']).to_string());
            }
            continue;
        }
        if depth < PNPM_PEER {
            peers = line.trim() == "peerDependencies:";
        }
        if line.trim() == "hasBin: true" {
            if let Some(package) = found.last_mut() {
                let unscoped = package.name.rsplit('/').next();
                package.programs.extend(unscoped.map(str::to_string));
            }
            continue;
        }
        if !line.starts_with("  ") || line.starts_with("   ") {
            continue;
        }
        let Some(key) = line.trim().strip_suffix(':') else {
            continue;
        };
        let key = key.trim_matches(['\'', '"']).trim_start_matches('/');
        let key = key.split('(').next().unwrap_or(key);
        let Some(at) = key.get(1..).and_then(|rest| rest.find('@')) else {
            continue;
        };
        let at = at + 1;
        found.push(Locked {
            name: key[..at].to_string(),
            version: key[at + 1..].to_string(),
            programs: Vec::new(),
            peers: Vec::new(),
        });
    }
    found
}

// npm writes JSON: under "packages", each key is an install path whose last
// node_modules/ segment names the package; a workspace link carries no version.
// A copy nested inside another package's node_modules is that party's own and
// unreachable from any unit, so only single-segment paths count as resolved.
// A package from git is resolved to an address ending in its commit. Each
// program a package installs is a key of its "bin", and each peer it names
// a key of its "peerDependencies".
fn npm_packages(text: &str) -> Vec<Locked> {
    let Ok(parsed) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(packages) = parsed
        .get("packages")
        .and_then(serde_json::Value::as_object)
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, entry) in packages {
        if key.matches("node_modules/").count() != 1 {
            continue;
        }
        let Some(position) = key.rfind("node_modules/") else {
            continue;
        };
        if entry
            .get("link")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        let Some(version) = entry.get("version").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let name = &key[position + "node_modules/".len()..];
        let resolved = entry.get("resolved").and_then(serde_json::Value::as_str);
        let keys = |table: &str| -> Vec<String> {
            let table = entry.get(table).and_then(serde_json::Value::as_object);
            table
                .map(|table| table.keys().cloned().collect())
                .unwrap_or_default()
        };
        found.push(Locked {
            name: name.to_string(),
            version: locked_version(version, resolved),
            programs: keys("bin"),
            peers: keys("peerDependencies"),
        });
    }
    found
}

#[cfg(test)]
mod tests {
    use super::locked;
    use super::peers;
    use super::programs;

    #[test]
    fn a_pnpm_lock_yields_each_package_with_peers_stripped() {
        let lock = "lockfileVersion: '9.0'\n\nimporters:\n  .:\n    dependencies:\n      \
                    lodash:\n        specifier: ^4.0.0\n        version: 4.17.21\n\n\
                    packages:\n\n  '@scope/kit@2.0.1':\n    resolution: {integrity: sha512-a}\n\n  \
                    lodash@4.17.21:\n    resolution: {integrity: sha512-b}\n\n  \
                    react-dom@18.2.0(react@18.2.0):\n    resolution: {integrity: sha512-c}\n";
        assert_eq!(
            locked("pnpm-lock.yaml", lock),
            [
                ("@scope/kit".to_string(), "2.0.1".to_string()),
                ("lodash".to_string(), "4.17.21".to_string()),
                ("react-dom".to_string(), "18.2.0".to_string()),
            ]
        );
    }

    #[test]
    fn a_package_locked_from_git_is_told_by_its_commit() {
        let commit = "a80ee0d831a8ee69f1fad5b4673491847975eb26";
        let npm = format!(
            r#"{{ "packages": {{
            "node_modules/odd": {{
                "version": "3.0.1",
                "resolved": "git+ssh://git@example.com/demo/odd.git#{commit}"
            }},
            "node_modules/even": {{ "version": "1.0.0", "resolved": "https://example.com/even.tgz" }}
        }} }}"#
        );
        assert_eq!(
            locked("package-lock.json", &npm),
            [
                ("even".to_string(), "1.0.0".to_string()),
                ("odd".to_string(), format!("3.0.1+{commit}")),
            ]
        );
        let pnpm = format!(
            "packages:\n\n  \
             odd@git+https://example.com/demo/odd.git#{commit}:\n    version: 3.0.1\n\n  \
             '@demo/keyed@git+ssh://git@example.com/demo/keyed.git#{commit}':\n    version: 1.0.0\n"
        );
        assert_eq!(
            locked("pnpm-lock.yaml", &pnpm),
            [
                (
                    "odd".to_string(),
                    format!("git+https://example.com/demo/odd.git#{commit}")
                ),
                (
                    "@demo/keyed".to_string(),
                    format!("git+ssh://git@example.com/demo/keyed.git#{commit}")
                ),
            ],
            "the name ends at the first at sign past a scope's own"
        );
    }

    #[test]
    fn an_npm_lock_keeps_what_units_reach_and_skips_links_and_nested_copies() {
        let lock = r#"{
          "packages": {
            "": { "name": "web", "version": "0.0.0" },
            "node_modules/@demo/ui": { "resolved": "../ui", "link": true },
            "node_modules/lodash": { "version": "4.17.21" },
            "apps/x/node_modules/lodash": { "version": "4.18.0" },
            "node_modules/a/node_modules/lodash": { "version": "4.17.20" }
          }
        }"#;
        assert_eq!(
            locked("package-lock.json", lock),
            [
                ("lodash".to_string(), "4.18.0".to_string()),
                ("lodash".to_string(), "4.17.21".to_string()),
            ]
        );
    }

    #[test]
    fn a_peer_is_named_with_the_package_naming_it_in_either_lock() {
        let named = |peer: &str, package: &str| (peer.to_string(), package.to_string());
        let npm = r#"{ "packages": {
          "node_modules/@demo/lint": {
            "version": "1.0.0",
            "peerDependencies": { "@demo/lint-types": ">=1", "plain": "*" },
            "peerDependenciesMeta": { "@demo/lint-types": { "optional": true } }
          },
          "node_modules/lodash": { "version": "4.17.21" }
        } }"#;
        assert_eq!(
            peers("package-lock.json", npm),
            [
                named("@demo/lint-types", "@demo/lint"),
                named("plain", "@demo/lint")
            ]
        );
        let pnpm =
            "packages:\n\n  '@demo/lint@1.0.0':\n    resolution: {integrity: sha512-a}\n    \
                    peerDependencies:\n      '@demo/lint-types': '>=1'\n      plain: '*'\n    \
                    peerDependenciesMeta:\n      '@demo/lint-types':\n        optional: true\n\n  \
                    lodash@4.17.21:\n    resolution: {integrity: sha512-b}\n    \
                    dependencies:\n      inner: 1.0.0\n";
        assert_eq!(
            peers("pnpm-lock.yaml", pnpm),
            [
                named("@demo/lint-types", "@demo/lint"),
                named("plain", "@demo/lint")
            ],
            "only what stands under a package's peers is a peer of it"
        );
    }

    #[test]
    fn a_program_is_named_as_the_npm_lock_names_it_and_as_its_package_where_pnpm_names_none() {
        let named = |program: &str, package: &str| (program.to_string(), package.to_string());
        let npm = r#"{ "packages": {
          "": { "name": "web", "bin": { "web": "src/cli.ts" } },
          "node_modules/@demo/router-cli": { "version": "1.0.0", "bin": { "tsr": "bin/tsr.cjs" } },
          "node_modules/lodash": { "version": "4.17.21" }
        } }"#;
        assert_eq!(
            programs("package-lock.json", npm),
            [named("tsr", "@demo/router-cli")]
        );
        let pnpm = "packages:\n\n  '@demo/gen@2.0.1':\n    resolution: {integrity: sha512-a}\n    \
                    hasBin: true\n\n  lodash@4.17.21:\n    resolution: {integrity: sha512-b}\n";
        assert_eq!(
            programs("pnpm-lock.yaml", pnpm),
            [named("gen", "@demo/gen")]
        );
    }
}
