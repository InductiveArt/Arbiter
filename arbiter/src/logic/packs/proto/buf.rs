use crate::domain::tool_run::ToolRun;

// The pinned buf every contract program runs through, the same one the
// record's tools are started by.
const BUF: [&str; 3] = ["npx", "--yes", "@bufbuild/buf@1.74.0"];

// How buf is started with the words given. Nothing is started here.
pub fn buf(words: &[&str]) -> ToolRun {
    ToolRun {
        program: BUF[0].to_string(),
        arguments: BUF[1..]
            .iter()
            .chain(words)
            .map(|word| (*word).to_string())
            .collect(),
        configs: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::buf;
    use super::BUF;
    use crate::domain::ecosystem::Ecosystem;
    use crate::logic::packs::proto::language::ADAPTER;

    #[test]
    fn buf_is_started_pinned_with_the_words_given_after_the_pin() {
        let run = buf(&["breaking", "--against", "image.binpb"]);
        assert_eq!(run.program, BUF[0]);
        assert_eq!(run.arguments[..2], BUF[1..]);
        assert_eq!(run.arguments[2..], ["breaking", "--against", "image.binpb"]);
        assert!(run.configs.is_empty(), "buf reads the unit's own configs");
    }

    #[test]
    fn every_tool_of_the_record_is_started_by_the_same_pinned_buf() {
        let record: Ecosystem = toml::from_str(ADAPTER).expect("the record reads");
        assert!(!record.tools.is_empty(), "the record declares its tools");
        for tool in &record.tools {
            for words in [Some(&tool.run), tool.fix.as_ref()].into_iter().flatten() {
                let pin: Vec<&str> = words.iter().take(BUF.len()).map(String::as_str).collect();
                assert_eq!(
                    pin, BUF,
                    "{} is started by another buf than the contract programs",
                    tool.name
                );
            }
        }
    }
}
