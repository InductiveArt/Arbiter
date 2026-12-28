use std::any::Any;
use std::path::PathBuf;
use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::value::encoded_value::EncodedValue;
use crate::value::value_type::ValueType;

// The key an item goes by, read from the item's value.
type ItemKeyFn = Arc<dyn Fn(&EncodedValue) -> Result<String, String> + Send + Sync>;

// A count read from the item's value: the slots it holds at least while it
// runs, or how early it goes.
type ItemCountFn = Arc<dyn Fn(&EncodedValue) -> usize + Send + Sync>;

// The file an item holds locked while it runs, read from the item's value.
type ItemLockFn = Arc<dyn Fn(&EncodedValue) -> Option<PathBuf> + Send + Sync>;

// A task run once for each item of a list, its outputs gathered into a list in
// the same order: the task, the item it reads, the list that item is taken
// from, what one run leaves, the list those are gathered into, the key each
// item goes by in the record, so an item keeps its name however the list
// around it changes, how many slots an item holds at least while it runs,
// whether it holds the slots a run measured it to need, how early an item
// goes while no run has seen it run, and the file an item holds locked while
// it runs.
#[derive(Clone)]
pub struct FanOut {
    pub task: String,
    pub item: ValueType,
    pub list: ValueType,
    pub output: ValueType,
    pub gathered: ValueType,
    key: ItemKeyFn,
    slots: ItemCountFn,
    measured: bool,
    lead: ItemCountFn,
    lock: ItemLockFn,
}

impl FanOut {
    pub fn of<T: Any + DeserializeOwned, U: Any>(
        task: &str,
        key: impl Fn(&T) -> String + Send + Sync + 'static,
    ) -> FanOut {
        FanOut {
            task: task.to_string(),
            item: ValueType::of::<T>(),
            list: ValueType::of::<Vec<T>>(),
            output: ValueType::of::<U>(),
            gathered: ValueType::of::<Vec<U>>(),
            key: Arc::new(move |item: &EncodedValue| {
                item.decoded::<T>()
                    .map(|item| key(&item))
                    .map_err(|error| error.to_string())
            }),
            slots: Arc::new(|_| 1),
            measured: false,
            lead: Arc::new(|_| 0),
            lock: Arc::new(|_| None),
        }
    }

    // An item holds at least as many slots as this tells of it, where its
    // run is stated to be several things at a time: a run counted as one
    // would put that many more on the machine than its slots say. What is
    // stated stands where a measure reads lower, as it does of a run whose
    // work is done by what it starts elsewhere, a container among them,
    // which no measure of its own processes sees. An item nothing is told
    // of holds one.
    pub fn holding<T: Any + DeserializeOwned>(
        mut self,
        slots: impl Fn(&T) -> usize + Send + Sync + 'static,
    ) -> FanOut {
        self.slots = Arc::new(move |item: &EncodedValue| {
            item.decoded::<T>().map_or(1, |item| slots(&item).max(1))
        });
        self
    }

    // An item's run is itself several things at a time, as many as it
    // turns out: it holds as many slots as the cores a run before measured
    // it using, and every slot while no run has seen it, when it may use
    // them all, never fewer than it is told to hold. Its slots are the
    // machine's where the runner shares them, so what it uses is counted
    // against every run there. An item not measured holds what it is told
    // to, of its run's own.
    pub fn measured(mut self) -> FanOut {
        self.measured = true;
        self
    }

    // Among the items no run before has seen run, one goes out ahead of
    // every one this tells less of: the run cannot know yet how long each
    // takes, and whoever fans the task may know which are likely the long
    // ones. Once a run has seen an item run, how long it took decides. An
    // item nothing is told of goes in the order of the list.
    pub fn leading<T: Any + DeserializeOwned>(
        mut self,
        lead: impl Fn(&T) -> usize + Send + Sync + 'static,
    ) -> FanOut {
        self.lead =
            Arc::new(move |item: &EncodedValue| item.decoded::<T>().map_or(0, |item| lead(&item)));
        self
    }

    // An item this names a file of runs only while it holds that file
    // locked, so of the items naming one file, in this run or any other on
    // the machine, one runs at a time. An item waiting for the file has not
    // begun and holds no slot. An item nothing is told of holds none.
    pub fn locking<T: Any + DeserializeOwned>(
        mut self,
        lock: impl Fn(&T) -> Option<PathBuf> + Send + Sync + 'static,
    ) -> FanOut {
        self.lock = Arc::new(move |item: &EncodedValue| {
            item.decoded::<T>().ok().and_then(|item| lock(&item))
        });
        self
    }

    // The key an item goes by, or why the item does not read as one.
    pub(crate) fn key_of(&self, item: &EncodedValue) -> Result<String, String> {
        (self.key)(item)
    }

    // The slots an item holds at least while it runs.
    pub(crate) fn slots_of(&self, item: &EncodedValue) -> usize {
        (self.slots)(item)
    }

    // Whether an item holds the slots a run measured it to need.
    pub(crate) fn is_measured(&self) -> bool {
        self.measured
    }

    // How early an item goes while no run has seen it run.
    pub(crate) fn lead_of(&self, item: &EncodedValue) -> usize {
        (self.lead)(item)
    }

    // The file an item holds locked while it runs.
    pub(crate) fn lock_of(&self, item: &EncodedValue) -> Option<PathBuf> {
        (self.lock)(item)
    }
}
