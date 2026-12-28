use std::any::Any;
use std::sync::Arc;

use serde::de::DeserializeOwned;

use crate::value::encoded_value::EncodedValue;
use crate::value::value_type::ValueType;

// The key an item goes by, read from the item's value.
type ItemKeyFn = Arc<dyn Fn(&EncodedValue) -> Result<String, String> + Send + Sync>;

// How many slots an item holds while it runs, read from the item's value.
type ItemSlotsFn = Arc<dyn Fn(&EncodedValue) -> usize + Send + Sync>;

// A task run once for each item of a list, its outputs gathered into a list in
// the same order: the task, the item it reads, the list that item is taken
// from, what one run leaves, the list those are gathered into, the key each
// item goes by in the record, so an item keeps its name however the list
// around it changes, and how many slots an item holds while it runs.
#[derive(Clone)]
pub struct FanOut {
    pub task: String,
    pub item: ValueType,
    pub list: ValueType,
    pub output: ValueType,
    pub gathered: ValueType,
    key: ItemKeyFn,
    slots: ItemSlotsFn,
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
        }
    }

    // An item holds as many slots as this tells of it, where its run is
    // itself several things at a time: a run counted as one would put that
    // many more on the machine than its slots say. An item nothing is told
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

    // The key an item goes by, or why the item does not read as one.
    pub(crate) fn key_of(&self, item: &EncodedValue) -> Result<String, String> {
        (self.key)(item)
    }

    // The slots an item holds while it runs.
    pub(crate) fn slots_of(&self, item: &EncodedValue) -> usize {
        (self.slots)(item)
    }
}
