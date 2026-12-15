use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;

// The file a module specifier reaches among the repository's files: itself,
// the source it is compiled from, with a TypeScript extension, or the index of
// the folder it names.
pub fn existing(path: &Path, present: &HashSet<&PathBuf>) -> Option<PathBuf> {
    let shown = path.to_string_lossy();
    let source = [".js", ".jsx"]
        .iter()
        .find_map(|compiled| shown.strip_suffix(compiled))
        .unwrap_or(&shown);
    for candidate in [
        shown.to_string(),
        format!("{source}.ts"),
        format!("{source}.tsx"),
        format!("{shown}/index.ts"),
        format!("{shown}/index.tsx"),
    ] {
        let candidate = PathBuf::from(candidate);
        if present.contains(&candidate) {
            return Some(candidate);
        }
    }
    None
}

// The contract a generated module answers for, by the name its generator gives
// the module: `./gen/invoice_pb.js` was generated from `invoice.proto`.
pub fn contract(specifier: &str) -> Option<&str> {
    let module = specifier.rsplit('/').next()?;
    let module = module.strip_suffix(".js").unwrap_or(module);
    module
        .strip_suffix("_pb")
        .or_else(|| module.strip_suffix(".pb"))
}

#[cfg(test)]
mod tests {
    use super::contract;

    #[test]
    fn a_generated_module_names_its_contract_however_its_import_is_written() {
        assert_eq!(contract("./gen/invoice_pb"), Some("invoice"));
        assert_eq!(contract("@/gen/invoice_pb.js"), Some("invoice"));
        assert_eq!(contract("./gen/invoice.pb"), Some("invoice"));
        assert_eq!(contract("./gen/invoice.js"), None);
    }
}
