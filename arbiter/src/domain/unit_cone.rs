use std::collections::BTreeMap;
use std::path::Path;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

use crate::domain::cone::Cone;

// A unit's input cone: the unit by its path from the listed folder, and the
// cone of every file its tools may read: the files it holds, and the units
// it stands on, however far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UnitCone {
    pub unit: PathBuf,
    #[serde(flatten)]
    pub cone: Cone,
}

// Every file a cone stands on among the unit cones given, by its path and
// the digest of its content: each it holds, and each a unit it stands on
// holds.
pub fn held<'cones>(
    cone: &'cones Cone,
    units: &'cones BTreeMap<PathBuf, UnitCone>,
) -> impl Iterator<Item = (&'cones Path, &'cones str)> {
    let stood_on = cone
        .stands_on
        .iter()
        .filter_map(|unit| Some(&units.get(unit)?.cone));
    std::iter::once(cone)
        .chain(stood_on)
        .flat_map(|cone| cone.holds.iter())
        .map(|(file, digest)| (file.as_path(), digest.as_str()))
}
