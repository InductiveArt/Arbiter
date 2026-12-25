use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::path::Path;

use crate::domain::finding::Finding;
use crate::logic::core::contracts::Contracts;
use crate::logic::core::repository::is_test;
use crate::logic::core::repository::Repo;
use crate::logic::packs::python::reading::Asking;
use crate::logic::packs::python::reading::Class;
use crate::logic::packs::python::reading::Reading;
use crate::logic::packs::python::resolve::Modules;

// A class standing where a protocol is asked names the protocol: a shape
// satisfied silently is an edge the graph cannot see. A name is read as the
// file writing it means it, so one name in two files is two things.
pub fn instances(readings: &[Reading], repo: &Repo) -> Vec<Finding> {
    let names = Names::of(readings);
    let mut classes: HashMap<usize, &Class> = HashMap::new();
    let mut protocols: HashSet<usize> = HashSet::new();
    let mut askings: HashMap<usize, Vec<&Asking>> = HashMap::new();
    for reading in readings {
        let doors = &reading.doors;
        for class in &doors.classes {
            classes.extend(names.own(reading, &class.name).map(|named| (named, class)));
        }
        protocols.extend(
            doors
                .protocols
                .iter()
                .filter_map(|name| names.own(reading, name)),
        );
        for asking in &doors.askings {
            if let Some(named) = names.own(reading, &asking.function) {
                askings.entry(named).or_default().push(asking);
            }
        }
    }
    let reaches = |class: usize, door: usize| -> bool {
        let mut stack = vec![class];
        let mut seen = HashSet::new();
        while let Some(at) = stack.pop() {
            let Some(placed) = classes.get(&at).filter(|_| seen.insert(at)) else {
                continue;
            };
            let (reading, _) = names.listed[at];
            for base in &placed.bases {
                let meant = names.meant(reading, base);
                // A base no import of its file names is taken at its word.
                if meant.contains(&door) || (meant.is_empty() && base == names.listed[door].1) {
                    return true;
                }
                stack.extend(meant);
            }
        }
        false
    };
    let held = |reading: &&Reading| {
        let unit = repo.unit_of(&reading.file);
        let fixture = is_test(&repo.units[unit].path) || is_test(&reading.file);
        !fixture && !reading.unjudged
    };
    let mut unnamed = BTreeSet::new();
    let mut findings = Vec::new();
    // A constructor written in one file, standing where another file's
    // annotation asks for types.
    let mut undeclared_door =
        |site: &Reading, constructor: &str, asker: &Reading, types: &[String]| {
            for class in names.meant(site, constructor) {
                let (holder, _) = names.listed[class];
                let Some(placed) = classes.get(&class).filter(|_| !holder.unjudged) else {
                    continue;
                };
                for asked in types {
                    for door in names.meant(asker, asked) {
                        if !protocols.contains(&door) || door == class || reaches(class, door) {
                            continue;
                        }
                        if unnamed.insert((class, door)) {
                            findings.push(Finding::integrity(
                                &holder.file,
                                placed.line,
                                "undeclared-protocol",
                                format!(
                                "{constructor} stands where {asked} is asked and names no such \
                                 base; a protocol satisfied by shape is still named"
                            ),
                            ));
                        }
                    }
                }
            }
        };
    for reading in readings.iter().filter(held) {
        for assign in &reading.doors.assigns {
            undeclared_door(reading, &assign.constructor, reading, &assign.types);
        }
    }
    for reading in readings.iter().filter(held) {
        for callarg in &reading.doors.callargs {
            for function in names.meant(reading, &callarg.callee) {
                let (asker, _) = names.listed[function];
                for asking in askings.get(&function).into_iter().flatten() {
                    let fits = match &callarg.keyword {
                        Some(keyword) => asking.keyword.as_ref() == Some(keyword),
                        None => asking.place == callarg.place,
                    };
                    if fits {
                        undeclared_door(reading, &callarg.constructor, asker, &asking.types);
                    }
                }
            }
        }
    }
    findings
}

// Every class and annotated function the readings define, each one a place
// in a list, so a name is told apart by the file defining it.
struct Names<'graph> {
    listed: Vec<(&'graph Reading, &'graph str)>,
    places: HashMap<(&'graph Path, &'graph str), usize>,
    modules: Modules<'graph>,
}

impl<'graph> Names<'graph> {
    fn of(readings: &'graph [Reading]) -> Names<'graph> {
        let mut listed = Vec::new();
        let mut places = HashMap::new();
        for reading in readings {
            let doors = &reading.doors;
            let classes = doors.classes.iter().map(|class| &class.name);
            let functions = doors.askings.iter().map(|asking| &asking.function);
            for name in classes.chain(functions) {
                places
                    .entry((reading.file.as_path(), name.as_str()))
                    .or_insert_with(|| {
                        listed.push((reading, name.as_str()));
                        listed.len() - 1
                    });
            }
        }
        let defined = places.iter().map(|(key, place)| (*key, vec![*place]));
        let modules = Modules::of(readings, defined.collect(), Contracts::default());
        Names {
            listed,
            places,
            modules,
        }
    }

    // What a file itself defines under a name.
    fn own(&self, reading: &Reading, name: &str) -> Option<usize> {
        self.places.get(&(reading.file.as_path(), name)).copied()
    }

    // What a name written in a file means: the file's own definition of it,
    // else each one its imports of the name reach.
    fn meant(&self, reading: &Reading, name: &str) -> Vec<usize> {
        if let Some(own) = self.own(reading, name) {
            return vec![own];
        }
        reading
            .imports
            .iter()
            .filter(|import| import.name == name)
            .flat_map(|import| {
                self.modules
                    .definitions(reading, &import.module, name, &mut HashSet::new())
            })
            .collect()
    }
}
