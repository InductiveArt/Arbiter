use std::any::type_name;
use std::any::Any;
use std::any::TypeId;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::Serialize;

use crate::context::task_context::TaskContext;
use crate::declaration::caching::CacheTest;
use crate::declaration::caching::Caching;
use crate::declaration::pull::Pull;
use crate::declaration::read::Read;
use crate::declaration::read::ReadInput;
use crate::record::task_failure::TaskFailure;
use crate::value::encoded_value::EncodedValue;
use crate::value::identity::Identity;
use crate::value::kept_folders::CACHE_DIR;
use crate::value::kept_folders::OUTPUTS_DIR;
use crate::value::task_cache::TaskCache;
use crate::value::task_cache_key::TaskCacheKey;
use crate::value::task_output_store::TaskOutputStore;
use crate::value::value_type::ValueType;

// The body as the process running it holds it: inputs in, encoded output out.
pub(crate) type TaskBody =
    Arc<dyn Fn(&mut TaskContext, Vec<ReadInput>) -> Result<Vec<u8>, TaskFailure> + Send + Sync>;

// A named unit of work: what it leaves said in one line, the reads it
// declares, the tasks it runs after, the one type it produces, or nothing,
// the body turning the first into the
// second, how long one attempt may take, how many more attempts a failure
// earns, its caching, and what it tells it is built from. A task is found by
// name in the process that runs it, so the name is its identity.
#[derive(Clone)]
pub struct Task {
    pub name: String,
    pub line: String,
    pub reads: Vec<Read>,
    pub produces: ValueType,
    body: TaskBody,
    pub timeout: Option<Duration>,
    pub retries: u32,
    pub caching: Caching,
    pub built_from: Option<String>,
}

impl Task {
    pub fn new<I, O, F>(name: &str, body: F) -> Task
    where
        I: Pull,
        O: Serialize + Any,
        F: Fn(&mut TaskContext, I) -> Result<O, TaskFailure> + Send + Sync + 'static,
    {
        Task {
            name: name.to_string(),
            line: String::new(),
            reads: I::reads(),
            produces: ValueType::of::<O>(),
            body: Arc::new(move |context, inputs| {
                let out = body(context, I::gather(inputs)?)?;
                serde_json::to_vec(&out).map_err(|error| {
                    TaskFailure::from(format!(
                        "the output of type {} does not encode: {error}",
                        type_name::<O>()
                    ))
                })
            }),
            timeout: None,
            retries: 0,
            caching: Caching::Never,
            built_from: None,
        }
    }

    pub fn line(mut self, line: &str) -> Task {
        self.line = line.to_string();
        self
    }

    // Nothing is no type: any number of tasks may leave it, and none reads it.
    pub fn leaves_nothing(&self) -> bool {
        self.produces.id == TypeId::of::<()>()
    }

    pub fn within(mut self, timeout: Duration) -> Task {
        self.timeout = Some(timeout);
        self
    }

    pub fn retries(mut self, more: u32) -> Task {
        self.retries = more;
        self
    }

    pub fn cached(mut self) -> Task {
        self.caching = Caching::Every;
        self
    }

    // Cached, the cache naming only the outputs the test accepts.
    pub fn cached_when<T: Any + DeserializeOwned>(
        mut self,
        accepts: impl Fn(&T) -> bool + Send + Sync + 'static,
    ) -> Task {
        self.caching = Caching::Accepted(CacheTest::of(accepts));
        self
    }

    // The code the task's output is computed by, as the task tells it: an
    // output is then kept under that instead of under the task executable,
    // so an executable rebuilt around the same code finds it again. Whoever
    // tells it answers for all the output is computed by.
    pub fn built_from(mut self, code: &str) -> Task {
        self.built_from = Some(code.to_string());
        self
    }

    // What an output is cached under: the task's code, the task's name and
    // every input but those that only place the work, so the same code on the
    // same inputs finds it again wherever it is placed.
    pub(crate) fn cache_key(&self, executable: &Identity, inputs: &[ReadInput]) -> TaskCacheKey {
        let keyed: Vec<(&Read, &ReadInput)> = self
            .reads
            .iter()
            .zip(inputs)
            .filter(|(read, _)| read.keyed)
            .collect();
        let whens: Vec<String> = keyed
            .iter()
            .map(|(read, _)| format!("{:?}", read.when))
            .collect();
        let outcomes: Vec<Option<String>> = keyed
            .iter()
            .map(|(_, input)| {
                input
                    .completion
                    .as_ref()
                    .map(|completion| format!("{:?}", completion.outcome))
            })
            .collect();
        // The code is the task executable, or what the task tells in its
        // place: each has its own part, so neither is read as the other.
        let told = self.built_from.as_deref().map(str::as_bytes);
        let executable = told.is_none().then(|| executable.as_str().as_bytes());
        let mut parts: Vec<Option<&[u8]>> = vec![executable, told, Some(self.name.as_bytes())];
        let inputs = keyed.iter().map(|(_, input)| *input);
        for ((when, input), outcome) in whens.iter().zip(inputs).zip(&outcomes) {
            parts.push(Some(when.as_bytes()));
            parts.push(input.value.as_ref().map(|value| &*value.bytes));
            parts.push(outcome.as_deref().map(str::as_bytes));
        }
        TaskCacheKey::of(&parts)
    }

    // Whether the root keeps what the task left on the value: an output a
    // run in the root would take from there, running nothing. It is asked
    // before any run asks for the output, of a task reading the value, as
    // an item of its list where it is fanned, and nothing else its output
    // is cached under. A task telling nothing it is built from is kept
    // under the executable running it, which only a run knows: of it, and
    // of a task reading more, the answer is no.
    pub fn keeps<T: Any + Serialize>(&self, value: &T, root: &Path) -> bool {
        let read = ValueType::of::<T>();
        let alone = |other: &Read| other.value_type == read || !other.keyed;
        if self.built_from.is_none() || !self.caching.replays() || !self.reads.iter().all(alone) {
            return false;
        }
        let Some(value) = EncodedValue::encoded(&[value])
            .ok()
            .and_then(|list| list.items().ok()?.pop())
        else {
            return false;
        };
        let inputs: Vec<ReadInput> = self
            .reads
            .iter()
            .map(|other| ReadInput {
                value: (other.value_type == read).then(|| value.clone()),
                completion: None,
            })
            .collect();
        // The executable is no part of the key of a task telling what it is
        // built from.
        let key = self.cache_key(&Identity::of(&[]), &inputs);
        TaskCache::at(root.join(CACHE_DIR))
            .get(&key)
            .is_some_and(|hash| {
                TaskOutputStore::at(root.join(OUTPUTS_DIR))
                    .read(&hash)
                    .is_ok()
            })
    }

    pub(crate) fn perform(
        &self,
        context: &mut TaskContext,
        inputs: Vec<ReadInput>,
    ) -> Result<Vec<u8>, TaskFailure> {
        (self.body)(context, inputs)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::time::Duration;

    use serde::Deserialize;
    use serde::Serialize;

    use super::Task;
    use crate::context::stop_token::StopToken;
    use crate::context::task_context::TaskContext;
    use crate::contract::RunId;
    use crate::contract::RunRecord;
    use crate::contract::TaskAttemptId;
    use crate::declaration::caching::Caching;
    use crate::declaration::pull::Done;
    use crate::declaration::pull::Failed;
    use crate::declaration::pull::In;
    use crate::declaration::read::Read;
    use crate::declaration::read::ReadInput;
    use crate::declaration::read::When;
    use crate::record::task_failure::TaskFailure;
    use crate::value::encoded_value::EncodedValue;
    use crate::value::value_type::ValueType;

    #[derive(Serialize, Deserialize)]
    struct Repo;
    #[derive(Serialize, Deserialize)]
    struct Graph(usize);

    fn attempt_id(path: &str) -> TaskAttemptId {
        TaskAttemptId::new(RunId::next(), path, 1)
    }

    fn context(path: &str) -> TaskContext {
        TaskContext::new(attempt_id(path), StopToken::new(), env::temp_dir())
    }

    fn value<T: Serialize>(value: &T) -> ReadInput {
        ReadInput {
            value: Some(EncodedValue::encoded(value).expect("encodes")),
            completion: None,
        }
    }

    #[test]
    fn a_task_declares_its_reads_from_its_signature() {
        let task = Task::new(
            "resolve",
            |_: &mut TaskContext, (_repo, _graph): (In<Repo>, In<Graph>)| Ok::<u8, TaskFailure>(1),
        );
        assert_eq!(
            task.reads,
            [
                Read::of::<Repo>(When::Passed),
                Read::of::<Graph>(When::Passed)
            ]
        );
        assert_eq!(task.produces, ValueType::of::<u8>());
    }

    #[test]
    fn a_task_declares_when_each_read_fires() {
        let task = Task::new(
            "revert",
            |_: &mut TaskContext, (_bad, _graph, _done): (Failed<Repo>, In<Graph>, Done<Repo>)| {
                Ok::<u8, TaskFailure>(1)
            },
        );
        let whens: Vec<When> = task.reads.iter().map(|read| read.when).collect();
        assert_eq!(whens, [When::Failed, When::Passed, When::Finished]);
    }

    #[test]
    fn a_decorated_body_keeps_the_task_s_declaration() {
        fn noted<I, O, F>(
            body: F,
        ) -> impl Fn(&mut TaskContext, I) -> Result<O, TaskFailure> + Send + Sync + 'static
        where
            F: Fn(&mut TaskContext, I) -> Result<O, TaskFailure> + Send + Sync + 'static,
        {
            move |context, input| {
                context.note("decorated");
                body(context, input)
            }
        }
        let plain = Task::new(
            "resolve",
            |_: &mut TaskContext, (_repo, _graph): (In<Repo>, In<Graph>)| Ok::<u8, TaskFailure>(1),
        );
        let decorated = Task::new(
            "resolve",
            noted(
                |_: &mut TaskContext, (_repo, _graph): (In<Repo>, In<Graph>)| {
                    Ok::<u8, TaskFailure>(1)
                },
            ),
        );
        assert_eq!(decorated.reads, plain.reads);
        assert_eq!(decorated.produces, plain.produces);
        let mut context = context("resolve");
        decorated
            .perform(&mut context, vec![value(&Repo), value(&Graph(1))])
            .expect("the body runs under the decoration");
        let attempt = context.finished(RunRecord::passed());
        assert_eq!(attempt.evidence, ["decorated"]);
    }

    #[test]
    fn a_task_reading_nothing_declares_no_reads() {
        let task = Task::new("scan", |_: &mut TaskContext, (): ()| {
            Ok::<u8, TaskFailure>(0)
        });
        assert!(task.reads.is_empty());
    }

    #[test]
    fn a_task_allows_one_attempt_of_any_length_and_computes_every_time_unless_told_otherwise() {
        let plain = Task::new("scan", |_: &mut TaskContext, (): ()| {
            Ok::<u8, TaskFailure>(0)
        });
        assert_eq!((plain.timeout, plain.retries), (None, 0));
        assert!(matches!(plain.caching, Caching::Never));
        let bounded = Task::new("scan", |_: &mut TaskContext, (): ()| {
            Ok::<u8, TaskFailure>(0)
        })
        .within(Duration::from_secs(30))
        .retries(2)
        .cached();
        assert_eq!(bounded.timeout, Some(Duration::from_secs(30)));
        assert_eq!(bounded.retries, 2);
        assert!(matches!(bounded.caching, Caching::Every));
    }

    #[test]
    fn a_task_cached_when_a_test_accepts_its_output_names_the_type_the_test_reads() {
        let task = Task::new("scan", |_: &mut TaskContext, (): ()| {
            Ok::<u8, TaskFailure>(0)
        })
        .cached_when(|code: &u8| *code == 0);
        match task.caching {
            Caching::Accepted(test) => assert_eq!(test.output, ValueType::of::<u8>()),
            _ => panic!("the task is not cached by its test"),
        }
    }

    #[test]
    fn a_task_says_in_one_line_what_it_leaves_once_told() {
        let plain = Task::new("scan", |_: &mut TaskContext, (): ()| {
            Ok::<u8, TaskFailure>(0)
        });
        assert_eq!(plain.line, "");
        let told = plain.line("every file of the unit");
        assert_eq!(told.line, "every file of the unit");
    }

    #[test]
    fn a_task_performs_its_body_on_the_decoded_inputs_and_encodes_its_output() {
        let task = Task::new("sum", |_: &mut TaskContext, (a, b): (In<u8>, In<u8>)| {
            Ok::<u8, TaskFailure>(*a + *b)
        });
        let mut context = context("sum");
        let out = task
            .perform(&mut context, vec![value(&3u8), value(&4u8)])
            .expect("the body adds");
        assert_eq!(out, b"7");
    }

    #[test]
    fn a_value_that_does_not_decode_as_its_type_fails_the_attempt_by_name() {
        let task = Task::new("sum", |_: &mut TaskContext, a: In<u8>| {
            Ok::<u8, TaskFailure>(*a)
        });
        let mut context = context("sum");
        let failed = task
            .perform(&mut context, vec![value(&"seven")])
            .expect_err("a string is not a u8");
        assert!(
            failed
                .reason
                .starts_with("the value handed as u8 does not decode"),
            "{}",
            failed.reason
        );
    }
}
