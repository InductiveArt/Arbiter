use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::Deserialize;
use serde::Serialize;

// What the TypeScript pack read from one file: what it imports and
// re-exports, what the laws read in it, and the shapes interfaces are
// satisfied through.
#[derive(Default, Serialize, Deserialize)]
pub struct Reading {
    pub file: PathBuf,
    // Whether what the file says is held against it, or it is read for what
    // it uses alone.
    pub held: bool,
    // The contract the file was generated from, by the path its head names.
    pub contract: Option<String>,
    pub imports: Vec<Import>,
    // The lines holding a type-only import, which erases at build time.
    pub typed: BTreeSet<usize>,
    pub reexports: Vec<Reexport>,
    pub forwards: Vec<Forward>,
    // The name the file offers as its default.
    pub default: Option<String>,
    pub doors: Doors,
}

// A name taken from a module specifier.
#[derive(Serialize, Deserialize)]
pub struct Import {
    pub from: String,
    pub name: String,
    pub line: usize,
}

// A re-export from a module specifier, a star forwarding every name.
#[derive(Serialize, Deserialize)]
pub struct Reexport {
    pub from: String,
    pub line: usize,
    pub star: bool,
}

// A name a re-export takes from its module, and the name it offers it under:
// a star for every name.
#[derive(Serialize, Deserialize)]
pub struct Forward {
    pub from: String,
    pub name: String,
    pub offered: String,
    pub line: usize,
}

// The shapes an interface is satisfied through: the interfaces, every class
// with its named heritage, each annotated parameter, and each construction
// standing at an annotated site.
#[derive(Default, Serialize, Deserialize)]
pub struct Doors {
    pub interfaces: Vec<String>,
    pub classes: Vec<Class>,
    pub askings: Vec<Asking>,
    pub assigns: Vec<Assign>,
    pub callargs: Vec<CallArg>,
}

#[derive(Serialize, Deserialize)]
pub struct Class {
    pub name: String,
    pub bases: Vec<String>,
    pub line: usize,
}

// One annotated parameter: its function, its position, and the type names
// its annotation asks for.
#[derive(Serialize, Deserialize)]
pub struct Asking {
    pub function: String,
    pub place: usize,
    pub types: Vec<String>,
}

// A construction declared where an annotation names the types it must be.
#[derive(Serialize, Deserialize)]
pub struct Assign {
    pub types: Vec<String>,
    pub construction: String,
}

// A construction passed to a call at a position among its arguments.
#[derive(Serialize, Deserialize)]
pub struct CallArg {
    pub callee: String,
    pub place: usize,
    pub construction: String,
}
