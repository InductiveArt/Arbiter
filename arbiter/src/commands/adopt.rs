use std::fs;
use std::path::Path;
use std::process::ExitCode;

use serde_json::json;
use serde_json::Value;

pub fn run(arguments: &[String]) -> ExitCode {
    if arguments.first().map(String::as_str) == Some("adopt") {
        let asked = arguments.get(1).cloned().unwrap_or_else(|| ".".to_string());
        let root = std::path::PathBuf::from(&asked);
        if !root.is_dir() {
            eprintln!("adopt: no folder at {asked}");
            return ExitCode::from(2);
        }
        let (told, stale) = adopted(&root);
        for line in told {
            println!("adopt: {line}");
        }
        if stale {
            eprintln!("adopt: a stale binary is a machine gap; update arbiter, then adopt again");
            return ExitCode::from(2);
        }
        return ExitCode::SUCCESS;
    }
    // Dispatched only for this command, so the guard always holds.
    ExitCode::from(2)
}

const SETTINGS: &str = ".claude/settings.json";

// The script every hook of arbiter's runs, told which event it runs for.
const SCRIPT: &str = ".claude/hooks/arbiter-session.sh";

// Each event arbiter hooks, and the word its script is handed for it.
const HOOKS: [(&str, &str); 2] = [("SessionStart", "start"), ("Stop", "stop")];

// Files an older arbiter adopted and this one no longer writes.
const RETIRED: [&str; 1] = [".claude/hooks/arbiter-stop.sh"];

// The agent layer, installed where agents will look. arbiter's own files
// (rules, skill, hook) follow the binary and are refreshed when they drift,
// never backwards: a file stamped by a newer arbiter is left, and the caller
// is told to update. A file arbiter retired is removed when its stamp says
// arbiter wrote it. settings.json is the repository's: arbiter's own hook
// entries in it follow the binary, and nothing else in it is touched.
fn adopted(root: &Path) -> (Vec<String>, bool) {
    let mut told = Vec::new();
    let mut stale = false;
    let owned: [(&str, &str); 6] = [
        (
            ".claude/agent-rules.md",
            include_str!("../../share/agent-rules.md"),
        ),
        (
            ".claude/skills/arbiter-quality/SKILL.md",
            include_str!("../../share/skills/arbiter-quality/SKILL.md"),
        ),
        (
            ".claude/skills/arbiter-method/SKILL.md",
            include_str!("../../share/skills/arbiter-method/SKILL.md"),
        ),
        (
            ".claude/skills/arbiter-genesis/SKILL.md",
            include_str!("../../share/skills/arbiter-genesis/SKILL.md"),
        ),
        (
            ".claude/skills/arbiter-arrival/SKILL.md",
            include_str!("../../share/skills/arbiter-arrival/SKILL.md"),
        ),
        (SCRIPT, include_str!("../../share/hooks/arbiter-session.sh")),
    ];
    for (place, content) in owned {
        let path = root.join(place);
        let expected = stamped(place, content);
        match fs::read_to_string(&path) {
            Ok(present) if present == expected => {
                told.push(format!("kept {place}"));
                continue;
            }
            Ok(present) if ahead(&present) => {
                let (major, minor, patch) = written_by(&present).unwrap_or((0, 0, 0));
                told.push(format!(
                    "left {place}: written by arbiter {major}.{minor}.{patch}, and this \
                     binary is {} — update the binary, not the file",
                    crate::logic::core::VERSION
                ));
                stale = true;
                continue;
            }
            Ok(_) => {
                if fs::write(&path, &expected).is_ok() {
                    told.push(format!("refreshed {place}"));
                }
                continue;
            }
            Err(_) => {}
        }
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::write(&path, &expected).is_ok() {
            told.push(format!("adopted {place}"));
        }
    }
    for place in RETIRED {
        let path = root.join(place);
        let ours = fs::read_to_string(&path).is_ok_and(|text| written_by(&text).is_some());
        if ours && fs::remove_file(&path).is_ok() {
            told.push(format!(
                "removed {place}, which this arbiter no longer writes"
            ));
        }
    }
    told.push(settled(&root.join(SETTINGS)));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(root.join(SCRIPT), fs::Permissions::from_mode(0o755));
    }
    let claude = root.join("CLAUDE.md");
    let pointer = "@.claude/agent-rules.md";
    match fs::read_to_string(&claude) {
        Ok(text) if text.contains(pointer) => told.push("kept CLAUDE.md".to_string()),
        Ok(text) => {
            let _ = fs::write(&claude, format!("{}\n{pointer}\n", text.trim_end()));
            told.push("pointed CLAUDE.md at the rules".to_string());
        }
        Err(_) => {
            let _ = fs::write(&claude, format!("{pointer}\n"));
            told.push("wrote CLAUDE.md pointing at the rules".to_string());
        }
    }
    (told, stale)
}

// The settings file with arbiter's hook entries as this binary writes them,
// and what was done to it. It is written only when they differ, and left
// whole when it does not read as a JSON object.
fn settled(path: &Path) -> String {
    let (present, verb) = match fs::read_to_string(path) {
        Ok(text) => match serde_json::from_str::<Value>(&text) {
            Ok(read) => (read, "refreshed arbiter's hooks in"),
            Err(_) => return format!("left {SETTINGS}: it does not read as JSON"),
        },
        Err(_) => (json!({}), "adopted"),
    };
    let Some(wanted) = hooked(present.clone()) else {
        return format!("left {SETTINGS}: it does not read as a JSON object of hooks");
    };
    if wanted == present && path.exists() {
        return format!("kept {SETTINGS}");
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let written = serde_json::to_string_pretty(&wanted)
        .map(|text| fs::write(path, format!("{text}\n")).is_ok())
        .unwrap_or(false);
    if written {
        format!("{verb} {SETTINGS}")
    } else {
        format!("left {SETTINGS}: it could not be written")
    }
}

// The settings with every hook entry running one of arbiter's scripts taken
// out, and a group that leaves empty with it, then arbiter's own entries
// added, one group for each event; none when the settings, their hooks, an
// event's groups or a group's hooks are not of the shapes the harness reads.
fn hooked(mut settings: Value) -> Option<Value> {
    let hooks = settings
        .as_object_mut()?
        .entry("hooks")
        .or_insert_with(|| json!({}))
        .as_object_mut()?;
    for groups in hooks.values_mut() {
        let groups = groups.as_array_mut()?;
        let mut kept = Vec::new();
        for mut group in groups.drain(..) {
            let entries = group.get_mut("hooks").and_then(Value::as_array_mut)?;
            let before = entries.len();
            entries.retain(|entry| !arbiter_owns(entry));
            if entries.len() == before || !entries.is_empty() {
                kept.push(group);
            }
        }
        *groups = kept;
    }
    for (event, word) in HOOKS {
        let groups = hooks
            .entry(event)
            .or_insert_with(|| json!([]))
            .as_array_mut()?;
        groups.push(json!({
            "hooks": [{
                "type": "command",
                "command": format!("bash \"$CLAUDE_PROJECT_DIR/{SCRIPT}\" {word}"),
            }]
        }));
    }
    Some(settings)
}

// Whether a hook entry runs one of the scripts arbiter adopts.
fn arbiter_owns(entry: &Value) -> bool {
    entry
        .get("command")
        .and_then(Value::as_str)
        .is_some_and(|command| command.contains("/.claude/hooks/arbiter-"))
}

// An adopted file's last line names its writer, in the comment form the
// file's own syntax reads.
pub fn stamped(place: &str, body: &str) -> String {
    let mark = if place.ends_with(".sh") {
        format!("# arbiter {}", crate::logic::core::VERSION)
    } else {
        format!("<!-- arbiter {} -->", crate::logic::core::VERSION)
    };
    format!("{}\n{mark}\n", body.trim_end())
}

pub fn written_by(text: &str) -> Option<(u64, u64, u64)> {
    let line = text.lines().rev().find(|line| !line.trim().is_empty())?;
    let line = line
        .trim()
        .trim_start_matches("<!--")
        .trim_end_matches("-->")
        .trim_start_matches('#')
        .trim();
    triple(line.strip_prefix("arbiter ")?)
}

// Whether a file's stamp names a newer arbiter than this binary: writing
// over it would move the law backwards.
pub fn ahead(text: &str) -> bool {
    match (written_by(text), triple(crate::logic::core::VERSION)) {
        (Some(theirs), Some(mine)) => theirs > mine,
        _ => false,
    }
}

fn triple(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let numbers = (
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    );
    if parts.next().is_some() {
        return None;
    }
    Some(numbers)
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;

    use serde_json::json;

    use super::adopted;
    use super::hooked;
    use super::stamped;

    // The settings an older arbiter wrote, beside the repository's own
    // permissions and its own Stop hook sharing a group with arbiter's.
    fn older() -> serde_json::Value {
        json!({
            "permissions": { "allow": ["Bash(npm test)"] },
            "hooks": {
                "Stop": [
                    { "hooks": [{ "type": "command",
                        "command": "bash \"$CLAUDE_PROJECT_DIR/.claude/hooks/arbiter-stop.sh\"" }] },
                    { "hooks": [
                        { "type": "command", "command": "say done" },
                        { "type": "command",
                          "command": "bash \"$CLAUDE_PROJECT_DIR/.claude/hooks/arbiter-stop.sh\"" }
                    ] }
                ],
                "PreToolUse": [
                    { "matcher": "Bash", "hooks": [{ "type": "command", "command": "audit" }] }
                ]
            }
        })
    }

    #[test]
    fn arbiter_s_hook_entries_follow_the_binary_and_every_other_setting_stays() {
        let session = |word: &str| {
            json!({ "hooks": [{ "type": "command",
                "command": format!("bash \"$CLAUDE_PROJECT_DIR/.claude/hooks/arbiter-session.sh\" {word}") }] })
        };
        assert_eq!(
            hooked(older()),
            Some(json!({
                "permissions": { "allow": ["Bash(npm test)"] },
                "hooks": {
                    "Stop": [
                        { "hooks": [{ "type": "command", "command": "say done" }] },
                        session("stop")
                    ],
                    "PreToolUse": [
                        { "matcher": "Bash", "hooks": [{ "type": "command", "command": "audit" }] }
                    ],
                    "SessionStart": [session("start")]
                }
            }))
        );
        let once = hooked(older()).expect("the settings read");
        assert_eq!(
            hooked(once.clone()),
            Some(once),
            "a second adoption changes nothing"
        );
    }

    #[test]
    fn settings_not_of_the_shapes_the_harness_reads_are_left_whole() {
        assert_eq!(hooked(json!(["not", "an", "object"])), None);
        assert_eq!(hooked(json!({ "hooks": { "Stop": "bash x" } })), None);
        assert_eq!(
            hooked(json!({ "hooks": { "Stop": [{ "command": "x" }] } })),
            None
        );
    }

    #[test]
    fn an_older_adoption_is_moved_to_the_session_hook_and_its_retired_script_removed() {
        let root = env::temp_dir().join(format!("arbiter-adopt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join(".claude/hooks")).expect("the folder is made");
        fs::write(
            root.join(".claude/settings.json"),
            serde_json::to_string_pretty(&older()).expect("the settings print"),
        )
        .expect("the settings are written");
        fs::write(
            root.join(".claude/hooks/arbiter-stop.sh"),
            stamped("arbiter-stop.sh", "#!/usr/bin/env bash\nexit 0\n"),
        )
        .expect("the old script is written");

        let (told, stale) = adopted(&root);
        assert!(!stale);
        assert!(told.contains(
            &"removed .claude/hooks/arbiter-stop.sh, which this arbiter no longer writes"
                .to_string()
        ));
        assert!(told.contains(&"refreshed arbiter's hooks in .claude/settings.json".to_string()));
        assert!(!root.join(".claude/hooks/arbiter-stop.sh").exists());
        assert!(root.join(".claude/hooks/arbiter-session.sh").is_file());
        let written: serde_json::Value = serde_json::from_str(
            &fs::read_to_string(root.join(".claude/settings.json")).expect("the settings read"),
        )
        .expect("the settings are JSON");
        assert_eq!(Some(written), hooked(older()));

        let (again, _) = adopted(&root);
        assert!(again.contains(&"kept .claude/settings.json".to_string()));
        let _ = fs::remove_dir_all(&root);
    }
}
