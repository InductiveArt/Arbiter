use std::fs;
use std::path::PathBuf;

use crate::domain::unit::shown;
use crate::logic::core::ecosystems::ecosystems;
use crate::logic::core::measures;
use crate::logic::core::repository::is_test;
use crate::report::gate_run::GateRun;

const TEMPLATE: &str = include_str!("court/court.html");

// The court: the run rendered whole as one page and one snapshot, written as
// evidence beside the report. The page is self-contained - the snapshot is
// embedded, nothing is fetched - and the snapshot alone is the contract any
// other console may draw from.
pub fn write(run: &GateRun) -> Option<PathBuf> {
    let folder = run.root().join(".arbiter").join("last");
    fs::create_dir_all(&folder).ok()?;
    let data = snapshot(run);
    fs::write(
        folder.join("graph.json"),
        serde_json::to_string_pretty(&data).ok()? + "\n",
    )
    .ok()?;
    let place = folder.join("court.html");
    fs::write(&place, page(&data)).ok()?;
    Some(place)
}

// The embedded form: `</` is split so no reason can close the script early.
pub fn page(data: &serde_json::Value) -> String {
    let embedded = data.to_string().replace("</", "<\\/");
    TEMPLATE.replace("/*ARBITER_DATA*/", &embedded)
}

// One task of the run tree, rendered with its subtree: the console draws the
// pipeline from this, however deep the features nested their work.
fn task_node(node: &crate::report::run_tree::Node) -> serde_json::Value {
    serde_json::json!({
        "op": node.op,
        "seconds": node.seconds,
        "evidence": node.evidence,
        "children": node.children.iter().map(task_node).collect::<Vec<serde_json::Value>>(),
    })
}

fn snapshot(run: &GateRun) -> serde_json::Value {
    let found = &run.graph;
    let outcomes: Vec<serde_json::Value> = run
        .outcomes
        .iter()
        .map(|outcome| {
            let mut output = outcome.output.clone();
            if output.len() > 30_000 {
                output.truncate(30_000);
                output.push_str("\n… truncated; the whole output is in the report");
            }
            serde_json::json!({
                "unit": shown(&outcome.unit),
                "pack": outcome.language,
                "check": outcome.check,
                "passed": outcome.passed,
                "warm": outcome.warm,
                "seconds": outcome.seconds,
                "output": output,
            })
        })
        .collect();
    let adapters: Vec<serde_json::Value> = ecosystems(&crate::logic::packs::languages())
        .unwrap_or_default()
        .iter()
        .map(|ecosystem| {
            let checks: Vec<&str> = ecosystem
                .tools
                .iter()
                .map(|tool| tool.name.as_str())
                .collect();
            serde_json::json!({ "pack": ecosystem.name, "checks": checks })
        })
        .collect();
    let units_list: Vec<serde_json::Value> = (0..found.repo.units.len())
        .map(|index| {
            let home = found.repo.units[index].path.clone();
            serde_json::json!({
                "name": found.repo.unit_name(index),
                "test": is_test(&home),
            })
        })
        .collect();
    let found_findings: Vec<serde_json::Value> = run
        .findings
        .iter()
        .map(|finding| {
            // The id hashes what the finding is, never where its line drifted:
            // the same offense yields the same id run after run.
            let mut digest = crate::logic::core::digest::Digest::new();
            digest.eat(finding.rule.as_deref().unwrap_or("").as_bytes());
            digest.eat(&[0]);
            digest.eat(finding.file.to_string_lossy().as_bytes());
            digest.eat(&[0]);
            digest.eat(finding.reason.as_bytes());
            let mut entry = finding.written();
            entry["id"] = serde_json::Value::from(digest.hex()[..12].to_string());
            entry
        })
        .collect();
    let rules: Vec<serde_json::Value> = crate::logic::laws::groups()
        .into_iter()
        .flat_map(|(group, members)| {
            members.into_iter().map(move |rule| {
                serde_json::json!({
                    "name": rule.name,
                    "law": rule.law,
                    "group": group,
                    "core": !crate::logic::laws::per_language(rule.name),
                    "record": matches!(rule.power, crate::logic::core::rule::Power::Record(_)),
                })
            })
        })
        .collect();
    let edges: Vec<serde_json::Value> = measures::drawn(found)
        .into_iter()
        .map(|(user, owner, breaks)| {
            serde_json::json!({ "user": user, "owner": owner, "breaks": breaks })
        })
        .collect();
    let families: Vec<serde_json::Value> = measures::families(found)
        .into_iter()
        .map(|family| {
            let drawn: Vec<serde_json::Value> = family
                .edges
                .into_iter()
                .map(|(from, to)| serde_json::json!({ "from": from, "to": to }))
                .collect();
            serde_json::json!({ "unit": family.unit, "place": family.place, "edges": drawn })
        })
        .collect();
    let declared = declared_units(run);
    let cycles: Vec<serde_json::Value> = measures::sibling_cycles(found)
        .into_iter()
        .map(|(place, members)| serde_json::json!({ "place": place, "members": members }))
        .collect();
    let counted: Vec<serde_json::Value> = run
        .ledger
        .counted
        .iter()
        .map(|suppression| {
            serde_json::json!({
                "file": suppression.file.to_string_lossy(),
                "line": suppression.line,
                "text": suppression.text,
            })
        })
        .collect();
    serde_json::json!({
        "version": crate::logic::core::VERSION,
        "root": run.root().to_string_lossy(),
        "units": run.units(),
        "files": run.files(),
        "foreign": found.repo.foreign.iter().map(|place| {
            serde_json::Value::String(place.to_string_lossy().to_string())
        }).collect::<Vec<serde_json::Value>>(),
        "outcomes": outcomes,
        "adapters": adapters,
        "resolved": found.edges.len(),
        "pipeline": run.steps.iter().map(task_node).collect::<Vec<serde_json::Value>>(),
        "unitsList": units_list,
        "findings": found_findings,
        "rules": rules,
        "edges": edges,
        "families": families,
        "declared": declared,
        "cycles": cycles,
        "suppressions": { "counted": counted, "added": run.ledger.added },
        "third": { "locked": run.ledger.third, "added": run.ledger.third_added },
    })
}

// The written unit declarations, so the panel shows intent beside the real.
fn declared_units(run: &GateRun) -> Vec<serde_json::Value> {
    let Ok(text) = fs::read_to_string(
        run.root()
            .join(crate::logic::core::declarations::DECLARATIONS),
    ) else {
        return Vec::new();
    };
    let Ok(parsed) = text.parse::<toml::Value>() else {
        return Vec::new();
    };
    let Some(units) = parsed.get("units").and_then(toml::Value::as_table) else {
        return Vec::new();
    };
    let listed = |value: &toml::Value, field: &str| -> Vec<String> {
        value
            .get(field)
            .and_then(toml::Value::as_array)
            .map(|list| {
                list.iter()
                    .filter_map(toml::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    units
        .iter()
        .map(|(name, value)| {
            let inner: Vec<serde_json::Value> = value
                .get("inner")
                .and_then(toml::Value::as_table)
                .map(|table| {
                    table
                        .iter()
                        .map(|(path, node)| {
                            serde_json::json!({
                                "path": path,
                                "deps": listed(node, "deps"),
                                "visibility": listed(node, "visibility"),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            serde_json::json!({
                "name": name,
                "deps": listed(value, "deps"),
                "visibility": listed(value, "visibility"),
                "inner": inner,
            })
        })
        .collect()
}
