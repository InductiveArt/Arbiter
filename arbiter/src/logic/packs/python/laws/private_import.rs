use crate::domain::finding::Finding;
use crate::logic::packs::python::reading::Reading;

// Each private name a file imports from another module: the underscore says
// the name serves its own module alone.
pub fn instances(readings: &[Reading]) -> Vec<Finding> {
    readings
        .iter()
        .flat_map(|reading| {
            reading.private_imports.iter().map(|import| {
                Finding::integrity(
                    &reading.file,
                    import.line,
                    "private-import",
                    format!(
                        "imports {} from {}; a name starting with _ stays in its module",
                        import.name, import.module
                    ),
                )
            })
        })
        .collect()
}
