use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// What the proto pack read from one contract: the types it refers to and
// the contracts it imports.
#[derive(Default, Serialize, Deserialize)]
pub struct Reading {
    pub file: PathBuf,
    pub typerefs: Vec<TypeRef>,
    // The contracts it imports, by the path written in the import.
    pub imports: Vec<String>,
}

// A type named where a field or a method takes it, possibly qualified.
#[derive(Serialize, Deserialize)]
pub struct TypeRef {
    pub name: String,
    pub line: usize,
}
