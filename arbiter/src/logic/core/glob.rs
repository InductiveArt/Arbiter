// Whether a path fits a pattern, segment by segment: `**` stands for any run
// of segments, none included, and `*` for any run of characters in one.
pub fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('/').collect();
    let path: Vec<&str> = path.split('/').collect();
    fits(&pattern, &path)
}

fn fits(pattern: &[&str], path: &[&str]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len()).any(|skipped| fits(rest, &path[skipped..])),
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(name, below)| named(first, name) && fits(rest, below)),
    }
}

fn named(pattern: &str, name: &str) -> bool {
    let Some((before, after)) = pattern.split_once('*') else {
        return pattern == name;
    };
    name.strip_prefix(before).is_some_and(|rest| {
        rest.char_indices()
            .map(|(at, _)| at)
            .chain([rest.len()])
            .any(|at| named(after, &rest[at..]))
    })
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn a_pattern_fits_a_path_segment_by_segment() {
        for (pattern, path, fitting) in [
            ("app/**/page.tsx", "app/page.tsx", true),
            ("app/**/page.tsx", "app/board/[id]/page.tsx", true),
            ("app/**/page.tsx", "src/app/page.tsx", false),
            ("app/**/page.tsx", "app/board/homepage.tsx", false),
            ("**/versions/*.py", "versions/a1_first.py", true),
            ("**/versions/*.py", "src/demo/versions/a1_first.py", true),
            ("**/versions/*.py", "src/demo/versions/deep/a1.py", false),
            ("**/*.stories.tsx", "src/Button.stories.tsx", true),
            ("**/*.stories.tsx", "src/Button.tsx", false),
            ("@storybook/*", "@storybook/react", true),
            ("@storybook/*", "storybook", false),
            ("next", "next", true),
            ("next", "next-auth", false),
        ] {
            assert_eq!(matches(pattern, path), fitting, "{pattern} over {path}");
        }
    }
}
