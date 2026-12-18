use crate::domain::ecosystem::Config;
use crate::domain::ecosystem::Ecosystem;
use crate::logic::core::language::Language;

// Every ecosystem the languages carry a record for, as the record declares
// it, with the config files its tools are pointed at, in the order of their
// names.
pub fn ecosystems(languages: &[&dyn Language]) -> Result<Vec<Ecosystem>, String> {
    let mut found = Vec::new();
    for language in languages {
        let Some(record) = language.adapter() else {
            continue;
        };
        let mut ecosystem: Ecosystem = toml::from_str(record).map_err(|error| {
            let message: Vec<&str> = error.message().lines().collect();
            format!(
                "the built-in record packs/{}/ecosystem.toml does not read: {}",
                language.label(),
                message.join(", ")
            )
        })?;
        ecosystem.configs = language
            .configs()
            .iter()
            .map(|(name, content)| Config {
                name: name.to_string(),
                content: content.to_string(),
            })
            .collect();
        found.push(ecosystem);
    }
    found.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(found)
}
