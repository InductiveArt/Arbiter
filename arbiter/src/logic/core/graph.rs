use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::logic::core::contracts::Contracts;
use crate::logic::core::conventions;
use crate::logic::core::declarations::stated_reads;
use crate::logic::core::declarations::stated_uses;
use crate::logic::core::definition::Def;
use crate::logic::core::definition::Definition;
use crate::logic::core::edge::Edge;
use crate::logic::core::generated::mark;
use crate::logic::core::generated::origin;
use crate::logic::core::generated::Origin;
use crate::logic::core::pack::languages;
use crate::logic::core::pack::Pack;
use crate::logic::core::reading_cache::ReadingCache;
use crate::logic::core::repository::Repo;
use crate::logic::core::standing::Standing;
use crate::logic::core::unit_use::UnitUse;
use crate::logic::core::units;

pub struct Graph {
    pub root: PathBuf,
    pub repo: Repo,
    pub defs: Vec<Def>,
    pub edges: Vec<Edge>,
    pub packs: Vec<Box<dyn Pack>>,
    pub scan_seconds: f64,
    pub resolve_seconds: f64,
}

impl Graph {
    // The uses the order and the doors inside a unit are read from: each use
    // of what source offers. What a test or a root offers is called from
    // outside the repository, and nothing inside its unit is built on it.
    pub fn source_edges(&self) -> impl Iterator<Item = &Edge> {
        let built_on = |edge: &&Edge| !self.repo.rooted(&self.defs[edge.def].file);
        self.edges.iter().filter(built_on)
    }
}

// The engine receives the packs: which packs exist is composition knowledge,
// and the base never knows the registry of its implementors.
pub fn graph(asked: &str, packs: Vec<Box<dyn Pack>>) -> Result<Graph, String> {
    let clock = std::time::Instant::now();
    let root = PathBuf::from(asked)
        .canonicalize()
        .map_err(|_| format!("no folder at {asked}"))?;
    let repo = units::scan(&root, &languages(&packs))?;
    let scan_seconds = clock.elapsed().as_secs_f64();
    let mut cache = ReadingCache::kept_in(&ReadingCache::place(&root));
    let mut found = read(root, repo, packs, &mut cache);
    found.scan_seconds = scan_seconds;
    Ok(found)
}

// The repository read into the graph: every file a language handles read for
// what it defines and uses, then each use resolved to what it reaches. What
// the user states of the repository that no file shows enters here, so every
// law reads it as it reads the rest. A file the cache holds as read is not
// read again.
pub fn read(
    root: PathBuf,
    mut repo: Repo,
    mut packs: Vec<Box<dyn Pack>>,
    cache: &mut ReadingCache,
) -> Graph {
    let clock = std::time::Instant::now();
    let languages = languages(&packs);
    repo.stated = stated_uses(&root, &repo);
    repo.reads = stated_reads(&root, &repo);
    for language in &languages {
        for (unit, words) in language.commands(&root, &repo) {
            repo.commands.entry(unit).or_default().extend(words);
        }
    }
    let held = conventions::held(&languages, &root, &repo);
    let mut rooted = conventions::roots(&held, &repo);
    rooted.extend(
        languages
            .iter()
            .flat_map(|language| language.roots(&root, &repo)),
    );
    repo.roots.extend(rooted);
    let mut defs: Vec<Def> = Vec::new();
    let mut generated: Vec<Generated> = Vec::new();
    let mut marked = BTreeMap::new();
    for file in &repo.files {
        let Ok(source) = fs::read_to_string(root.join(file)) else {
            continue;
        };
        let name = file
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_default();
        let Some(index) = languages
            .iter()
            .position(|language| language.handles(&name))
        else {
            continue;
        };
        let unit = repo.unit_of(file);
        let standing = Standing::of(file, &source, languages[index], &repo);
        if let Some(origin) = origin(file, &source) {
            generated.push(Generated {
                file: file.clone(),
                pack: index,
                origin,
            });
        }
        marked.extend(mark(&source).map(|mark| (file.clone(), mark)));
        for mut read in packs[index].scan(file, &source, standing, cache) {
            read.self_used |= standing == Standing::Generated
                || conventions::taken(&held, index, unit, &read.marks);
            defs.push(Def::placed(read, file.clone(), unit, index));
        }
    }
    repo.marked = marked;
    let offered = stand_ins(&defs, &generated, &repo);
    defs.extend(offered);
    let mut edges = Vec::new();
    for (index, pack) in packs.iter().enumerate() {
        edges.extend(pack.resolve(index, &defs, &root, &repo));
    }
    edges.extend(carried(&defs, &edges, &generated));
    Graph {
        root,
        repo,
        defs,
        edges,
        packs,
        scan_seconds: 0.0,
        resolve_seconds: clock.elapsed().as_secs_f64(),
    }
}

// A file a generator wrote, as the graph holds it: the pack reading it and
// what it was written from.
struct Generated {
    file: PathBuf,
    pack: usize,
    origin: Origin,
}

// What a generated file offers and writes nowhere. A file writing out none
// of the names its contracts define builds each as it runs, or leaves each
// to a file its language reads beside it, and whoever takes one takes it
// from this file: each stands in it where the file opens, as its
// generator's.
fn stand_ins(defs: &[Def], generated: &[Generated], repo: &Repo) -> Vec<Def> {
    let contracts = Contracts::of(defs);
    let mut written: HashMap<&Path, HashSet<&str>> = HashMap::new();
    for def in defs {
        written.entry(&def.file).or_default().insert(&def.name);
    }
    let mut offered = Vec::new();
    for file in generated {
        let own = written.get(file.file.as_path());
        let writes = |name: &str| own.is_some_and(|own| own.contains(name));
        let held = contracts.definitions(&file.origin);
        if held.iter().any(|(_, def)| writes(&def.name)) {
            continue;
        }
        let names: BTreeSet<&str> = held.iter().map(|(_, def)| def.name.as_str()).collect();
        for name in names {
            let read = Definition {
                self_used: true,
                ..Definition::read(name.to_string(), 1, &[])
            };
            let unit = repo.unit_of(&file.file);
            offered.push(Def::placed(read, file.file.clone(), unit, file.pack));
        }
    }
    offered
}

// Each generated definition something uses, using in its turn the definitions
// of its contracts that its name stands for: a consumer is built on the
// generated code, and the generated code from the contract. A generated file
// answers for what it was written from, and one written from no contract of
// the repository for what the generated code it uses was written from, as a
// service's code is written beside its messages'. What the files answering
// for the same contracts take from each other is no use of them: a header's
// own implementation names every message, touched or not.
fn carried(defs: &[Def], edges: &[Edge], generated: &[Generated]) -> Vec<Edge> {
    let contracts = Contracts::of(defs);
    let written: HashMap<&Path, &Origin> = generated
        .iter()
        .map(|file| (file.file.as_path(), &file.origin))
        .collect();
    let mut answers: HashMap<&Path, BTreeSet<&Origin>> = written
        .iter()
        .filter(|(_, origin)| !contracts.definitions(origin).is_empty())
        .map(|(file, origin)| (*file, BTreeSet::from([*origin])))
        .collect();
    let named: HashMap<&Path, &Origin> = answers
        .iter()
        .flat_map(|(file, origins)| origins.iter().map(|origin| (*file, *origin)))
        .collect();
    for edge in edges {
        let user = edge.file.as_path();
        if written.contains_key(user) && !named.contains_key(user) {
            if let Some(origin) = named.get(defs[edge.def].file.as_path()) {
                answers.entry(user).or_default().insert(origin);
            }
        }
    }
    let used: BTreeSet<usize> = edges
        .iter()
        .filter(|edge| {
            answers.get(edge.file.as_path()) != answers.get(defs[edge.def].file.as_path())
        })
        .map(|edge| edge.def)
        .collect();
    used.into_iter()
        .filter_map(|from| Some((from, answers.get(defs[from].file.as_path())?)))
        .flat_map(|(from, origins)| {
            let standing_for: BTreeSet<usize> = origins
                .iter()
                .flat_map(|origin| contracts.named(origin, &defs[from].name))
                .collect();
            let carried = standing_for.into_iter();
            carried.map(move |of| Edge::carried(of, from, defs))
        })
        .collect()
}

// Every use of one unit by another, each pair once at the first place that
// says so: a file reaching a definition of the other unit, in the order the
// uses were resolved, then what the user states where no file does. The one
// reading of the unit graph every law, cone and query of it stands on.
pub fn unit_uses(repo: &Repo, defs: &[Def], edges: &[Edge]) -> Vec<UnitUse> {
    let reached = edges.iter().map(|edge| UnitUse {
        user: edge.unit,
        owner: defs[edge.def].unit,
        file: edge.file.clone(),
        line: edge.line,
    });
    let mut seen = BTreeSet::new();
    reached
        .chain(repo.stated.iter().cloned())
        .filter(|used| used.user != used.owner && seen.insert((used.user, used.owner)))
        .collect()
}

// Tarjan's strongly connected components over an indexed adjacency: the one
// graph primitive every order law stands on.
struct Tarjan<'graph> {
    adjacency: &'graph [BTreeSet<usize>],
    index: Vec<Option<usize>>,
    low: Vec<usize>,
    on_stack: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    groups: Vec<Vec<usize>>,
}

pub fn strongly_connected(adjacency: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let count = adjacency.len();
    let mut state = Tarjan {
        adjacency,
        index: vec![None; count],
        low: vec![0; count],
        on_stack: vec![false; count],
        stack: Vec::new(),
        next: 0,
        groups: Vec::new(),
    };
    for at in 0..count {
        if state.index[at].is_none() {
            visit(&mut state, at);
        }
    }
    state.groups
}

fn visit(state: &mut Tarjan, at: usize) {
    state.index[at] = Some(state.next);
    state.low[at] = state.next;
    state.next += 1;
    state.stack.push(at);
    state.on_stack[at] = true;
    for &to in state.adjacency[at].iter() {
        if state.index[to].is_none() {
            visit(state, to);
            state.low[at] = state.low[at].min(state.low[to]);
        } else if state.on_stack[to] {
            if let Some(entered) = state.index[to] {
                state.low[at] = state.low[at].min(entered);
            }
        }
    }
    if Some(state.low[at]) != state.index[at] {
        return;
    }
    let mut group = Vec::new();
    while let Some(popped) = state.stack.pop() {
        state.on_stack[popped] = false;
        group.push(popped);
        if popped == at {
            break;
        }
    }
    group.sort_unstable();
    state.groups.push(group);
}
