use arbiter::logic::packs::graphed;
use arbiter::queries::clones::clones;

const CLONES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/clones");

#[test]
fn structure_groups_the_shapes_and_text_splits_exact_from_renamed() {
    let found = graphed(CLONES).expect("the fixture folder exists");
    let shown: Vec<String> = clones(&found)
        .iter()
        .map(|group| {
            format!(
                "{} {}",
                if group.exact { "exact" } else { "renamed" },
                group
                    .places
                    .iter()
                    .map(|place| format!(
                        "{}:{} {}",
                        place.file.to_string_lossy(),
                        place.line,
                        place.title
                    ))
                    .collect::<Vec<String>>()
                    .join(", ")
            )
        })
        .collect();
    assert_eq!(
        shown,
        [
            "renamed chorus.ts:1 chorus, verse.ts:1 verse",
            "exact chorus.ts:12 anthem, verse.ts:12 anthem",
        ]
    );
}
