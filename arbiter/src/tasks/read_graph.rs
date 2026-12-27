use task_runner::context::task_context::TaskContext;
use task_runner::declaration::pull::In;
use task_runner::declaration::task::Task;
use task_runner::record::task_failure::TaskFailure;

use crate::domain::folder::Folder;
use crate::domain::found_units::FoundUnits;
use crate::logic::core::graph;
use crate::logic::core::graph_data::GraphData;
use crate::logic::core::reading_cache::ReadingCache;
use crate::logic::core::units;

pub fn read_graph_task() -> Task {
    Task::new(
        "read_graph",
        |context: &mut TaskContext, (folder, found): (In<Folder>, In<FoundUnits>)| {
            read_graph(context, &folder, &found)
        },
    )
    .line(
        "the units found read into the graph: every file a language handles read for what it \
         defines and uses, each use resolved to the definitions it reaches, written out with \
         each language's readings; a file read by a run before from the same source is not \
         read again",
    )
}

fn read_graph(
    context: &mut TaskContext,
    folder: &Folder,
    found: &FoundUnits,
) -> Result<GraphData, TaskFailure> {
    let repo = units::repo(found.clone(), &crate::logic::packs::languages());
    let kept = ReadingCache::place(&folder.path);
    let mut cache = ReadingCache::kept_in(&kept);
    let graph = graph::read(
        folder.path.clone(),
        repo,
        crate::logic::packs::all(),
        &mut cache,
    );
    if let Err(error) = cache.write(&kept) {
        context.note(format!("the readings could not be kept: {error}"));
    }
    context.measure("files", graph.repo.files.len() as f64);
    context.measure("definitions", graph.defs.len() as f64);
    context.measure("edges", graph.edges.len() as f64);
    GraphData::of(&graph).map_err(TaskFailure::from)
}
