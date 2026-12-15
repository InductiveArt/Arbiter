use std::path::PathBuf;

// A specifier a configuration file declares, and the places it leads: a star
// in it stands for one span, carried into each place where that holds one.
pub struct Alias {
    pub pattern: String,
    // Paths from the repository, tried in order.
    pub places: Vec<PathBuf>,
}

impl Alias {
    // The places a specifier leads, by what it writes at the star.
    pub fn leads(&self, span: &str) -> Vec<PathBuf> {
        self.places
            .iter()
            .map(|place| PathBuf::from(place.to_string_lossy().replacen('*', span, 1)))
            .collect()
    }
}

// The alias a specifier is read through, with what it writes at the star. The
// closest pattern is read alone, as the compiler reads it: one without a star,
// else the one spelling most before it.
pub fn closest<'read>(
    aliases: &'read [Alias],
    from: &'read str,
) -> Option<(&'read Alias, &'read str)> {
    aliases
        .iter()
        .filter_map(|alias| Some((alias, spanned(from, &alias.pattern)?)))
        .max_by_key(|(alias, _)| alias.pattern.find('*').unwrap_or(usize::MAX))
}

// What a specifier writes where a pattern holds its star, or nothing where the
// two are equal; None where the pattern does not admit the specifier.
pub fn spanned<'from>(from: &'from str, pattern: &str) -> Option<&'from str> {
    match pattern.split_once('*') {
        Some((head, tail)) => from.strip_prefix(head)?.strip_suffix(tail),
        None => (from == pattern).then_some(""),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::closest;
    use super::spanned;
    use super::Alias;

    #[test]
    fn a_pattern_admits_only_what_its_star_spans() {
        assert_eq!(spanned("@ui/icons/arrow", "@ui/icons/*"), Some("arrow"));
        assert_eq!(spanned("@ui/parts/arrow", "@ui/icons/*"), None);
        assert_eq!(spanned("@ui/icons", "@ui/icons/*"), None);
        assert_eq!(spanned("@ui/test", "@ui/test"), Some(""));
    }

    #[test]
    fn the_closest_pattern_leads_whatever_order_they_are_written_in() {
        let alias = |pattern: &str, place: &str| Alias {
            pattern: pattern.to_string(),
            places: vec![PathBuf::from(place)],
        };
        let aliases = [
            alias("*", "any/*"),
            alias("@/parts/*", "parts/*.ts"),
            alias("@/*", "src/*"),
            alias("@/parts/one", "one.ts"),
        ];
        let first = |from: &str| {
            let (alias, span) = closest(&aliases, from).expect("a star admits all");
            alias.leads(span)[0].clone()
        };
        assert_eq!(first("@/parts/one"), PathBuf::from("one.ts"));
        assert_eq!(first("@/parts/two"), PathBuf::from("parts/two.ts"));
        assert_eq!(first("@/deps"), PathBuf::from("src/deps"));
        assert_eq!(first("react"), PathBuf::from("any/react"));
    }
}
