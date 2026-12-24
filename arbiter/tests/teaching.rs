use arbiter::commands::adopt::ahead;
use arbiter::commands::adopt::stamped;
use arbiter::commands::adopt::written_by;
use arbiter::commands::table::COMMANDS;
use arbiter::logic::core::word::Word;
use arbiter::logic::core::VERSION;

#[test]
fn the_skill_speaks_each_command_with_its_own_line() {
    let skill = include_str!("../share/skills/arbiter-quality/SKILL.md");
    for (call, line) in COMMANDS {
        let command = call.split_whitespace().next().unwrap_or(call);
        assert!(
            skill.contains(&format!("arbiter {command}")),
            "the skill never names {command}"
        );
        assert!(
            skill.contains(line),
            "the skill drifts from the command {command}: {line}"
        );
    }
}

#[test]
fn the_skill_gives_each_rule_its_expected_fix_and_names_no_other() {
    let skill = include_str!("../share/skills/arbiter-quality/SKILL.md");
    let start = skill
        .find("## Expected fixes")
        .expect("the skill has its fix table");
    let end = skill[start..]
        .find("\n## ")
        .map_or(skill.len(), |at| start + at + 1);
    let mut named = std::collections::BTreeSet::new();
    for row in skill[start..end]
        .lines()
        .filter(|line| line.starts_with("| "))
    {
        let first = row.split('|').nth(1).unwrap_or("");
        for (at, part) in first.split('`').enumerate() {
            if at % 2 == 1 {
                named.insert(part.to_string());
            }
        }
    }
    let known: std::collections::BTreeSet<String> = arbiter::logic::laws::matrix()
        .iter()
        .map(|rule| rule.name.to_string())
        .collect();
    let stray: Vec<&String> = named.difference(&known).collect();
    let missing: Vec<&String> = known.difference(&named).collect();
    assert!(stray.is_empty(), "the skill names no rule by {stray:?}");
    assert!(missing.is_empty(), "the skill gives no fix for {missing:?}");
}

#[test]
fn each_word_the_gate_takes_from_the_user_is_named_as_the_user_s_to_write() {
    let skill = include_str!("../share/skills/arbiter-quality/SKILL.md");
    let start = skill
        .find("## What only the user decides")
        .expect("the skill says what the user decides");
    let end = skill[start + 1..]
        .find("\n## ")
        .map_or(skill.len(), |at| start + 1 + at);
    let rules = include_str!("../share/agent-rules.md");
    for word in Word::ALL {
        let taught = word.taught();
        assert!(
            skill[start..end].contains(taught),
            "the skill leaves {taught} out of what only the user decides"
        );
        assert!(
            rules.contains(taught),
            "the agent rules never name {taught}"
        );
    }
}

#[test]
fn every_rule_sits_in_exactly_one_group() {
    let mut counts = std::collections::HashMap::new();
    for (_, members) in arbiter::logic::laws::groups() {
        for rule in members {
            *counts.entry(rule.name).or_insert(0) += 1;
        }
    }
    for rule in arbiter::logic::laws::matrix() {
        assert_eq!(
            counts.get(rule.name),
            Some(&1),
            "{} sits in no group, or in two",
            rule.name
        );
    }
}

#[test]
fn a_gated_law_drills_but_is_not_findable() {
    for rule in arbiter::logic::laws::matrix() {
        assert!(
            arbiter::logic::laws::drillable(rule.name),
            "{} names no rule",
            rule.name
        );
        if rule.gated {
            assert!(!arbiter::logic::laws::findable(rule.name));
        } else {
            assert!(
                arbiter::logic::laws::findable(rule.name),
                "{} should be findable",
                rule.name
            );
        }
    }
}

#[test]
fn a_stamp_names_the_arbiter_that_wrote_the_file() {
    let page = stamped("SKILL.md", "---\nname: x\n---\nthe law\n");
    let hook = stamped("arbiter-session.sh", "#!/bin/bash\nexit 0\n");
    assert!(page
        .trim_end()
        .ends_with(&format!("<!-- arbiter {VERSION} -->")));
    assert!(hook.trim_end().ends_with(&format!("# arbiter {VERSION}")));
    assert_eq!(written_by(&page), written_by(&hook));
    assert!(written_by(&page).is_some());
    assert_eq!(written_by("no stamp at all\n"), None);
}

#[test]
fn a_file_from_a_newer_arbiter_is_never_written_backwards() {
    assert!(ahead("the law\n<!-- arbiter 9999.0.0 -->\n"));
    assert!(!ahead("the law\n<!-- arbiter 0.0.1 -->\n"));
    assert!(!ahead(&stamped("SKILL.md", "the law\n")));
    assert!(!ahead("no stamp at all\n"));
}
