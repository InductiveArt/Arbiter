use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use crate::kernel::file_lock::try_locked;

// How long a run waits before it asks the machine again for slots it was
// refused: each asking opens and locks a file a slot.
const PACE: Duration = Duration::from_millis(25);

// The file of the folder shared a run holds while it gathers slots.
const LINE: &str = "line";

// The slots of a run: how many attempts' worth of work it has out at one
// time. Each is the run's own to give, and where the run shares its slots
// with the others on the machine, each is also a file of the folder they
// share, held locked while an attempt holds the slot, so the runs sharing
// the folder never hold more between them than one of them has.
//
// A run refused the slots an attempt needs holds the folder's line and
// gathers them as they come free: only the run holding the line takes a
// slot, so an attempt needing many is never kept waiting by a stream of
// attempts needing one, in this run or any other, and no two runs wait on
// each other holding half of what each needs.
pub(crate) struct Slots {
    count: usize,
    free: BTreeSet<usize>,
    shared: Option<PathBuf>,
    line: Option<File>,
    gathered: Vec<(usize, File)>,
    refused: Option<Instant>,
}

// The folder a run shares its slots in, unless an attempt above this
// process holds slots of it: what that attempt starts stands on them.
pub(crate) fn shared(folder: Option<PathBuf>, held_above: Option<&OsStr>) -> Option<PathBuf> {
    folder.filter(|folder| held_above != Some(folder.as_os_str()))
}

// The slots an attempt holds, the first of them telling it apart, and the
// files of those the machine shares, with their folder.
#[derive(Default)]
pub(crate) struct Held {
    slots: Vec<usize>,
    files: Vec<File>,
    folder: Option<PathBuf>,
}

impl Held {
    // The folder of the slots held, where they are a machine's.
    pub(crate) fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub(crate) fn first(&self) -> usize {
        self.slots.first().copied().unwrap_or_default()
    }

    pub(crate) fn count(&self) -> usize {
        self.slots.len()
    }
}

impl Slots {
    pub(crate) fn new(count: usize, shared: Option<PathBuf>) -> Slots {
        let count = count.max(1);
        Slots {
            count,
            free: (0..count).collect(),
            shared,
            line: None,
            gathered: Vec::new(),
            refused: None,
        }
    }

    pub(crate) fn count(&self) -> usize {
        self.count
    }

    // Whether asking for the slots may give them now: the run has that many
    // to give, and was not refused the machine's a moment ago.
    pub(crate) fn may_give(&self, wanted: usize, of_machine: bool) -> bool {
        let paced = self.refused.is_some_and(|at| at.elapsed() < PACE);
        self.free.len() + self.gathered.len() >= wanted && !(of_machine && paced)
    }

    // The slots wanted, or none while they are not all to be had: the run's
    // own, and the machine's where they are asked of it and the run shares
    // them. Refused the machine's, the run keeps the line and what it
    // gathered until it is given them or lets go.
    pub(crate) fn take(&mut self, wanted: usize, of_machine: bool) -> io::Result<Option<Held>> {
        let folder = self.shared.clone().filter(|_| of_machine);
        let Some(folder) = folder else {
            if self.free.len() < wanted {
                return Ok(None);
            }
            let slots = (0..wanted).filter_map(|_| self.free.pop_first());
            return Ok(Some(Held {
                slots: slots.collect(),
                ..Held::default()
            }));
        };
        self.refused = Some(Instant::now());
        if self.line.is_none() {
            self.line = try_locked(&folder.join(LINE))?;
        }
        if self.line.is_none() {
            return Ok(None);
        }
        let free: Vec<usize> = self.free.iter().copied().collect();
        for slot in free {
            if self.gathered.len() >= wanted {
                break;
            }
            if let Some(file) = try_locked(&folder.join(slot.to_string()))? {
                self.free.remove(&slot);
                self.gathered.push((slot, file));
            }
        }
        if self.gathered.len() < wanted {
            return Ok(None);
        }
        let (slots, files) = self.gathered.drain(..wanted).unzip();
        self.let_go();
        Ok(Some(Held {
            slots,
            files,
            folder: Some(folder),
        }))
    }

    // The line and what was gathered are given up: no attempt of the run
    // waits for the machine's slots.
    pub(crate) fn let_go(&mut self) {
        self.free
            .extend(self.gathered.drain(..).map(|(slot, _)| slot));
        self.line = None;
        self.refused = None;
    }

    // An attempt ended: its slots are the run's to give again, and their
    // files another's to lock.
    pub(crate) fn give_back(&mut self, held: Held) {
        self.free.extend(held.slots);
        drop(held.files);
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::PathBuf;
    use std::process;
    use std::thread;
    use std::time::Duration;
    use std::time::Instant;

    use super::shared;
    use super::Held;
    use super::Slots;
    use super::PACE;

    fn folder(name: &str) -> PathBuf {
        let folder = env::temp_dir().join(format!("task-runner-slots-{name}-{}", process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }

    // The machine's slots asked for as a run does, again after its pace, for
    // five seconds at most. A program another test starts holds a copy of
    // every open file until it begins, a lock let go among them, so a slot
    // given back may be free only a moment later.
    fn given(slots: &mut Slots, wanted: usize) -> Option<Held> {
        let begun = Instant::now();
        loop {
            let held = slots.take(wanted, true).expect("the files lock");
            if held.is_some() || begun.elapsed() > Duration::from_secs(5) {
                return held;
            }
            thread::sleep(PACE);
        }
    }

    #[test]
    fn a_run_gives_its_own_slots_until_none_is_left_and_again_once_they_are_given_back() {
        let mut slots = Slots::new(3, None);
        let two = slots
            .take(2, true)
            .expect("nothing locks")
            .expect("two are free");
        assert_eq!((two.first(), two.count()), (0, 2));
        assert!(!slots.may_give(2, true));
        assert!(slots.take(2, true).expect("nothing locks").is_none());
        let one = slots
            .take(1, false)
            .expect("nothing locks")
            .expect("one is free");
        assert_eq!(one.first(), 2);
        slots.give_back(two);
        assert!(slots.take(2, false).expect("nothing locks").is_some());
    }

    #[test]
    fn runs_sharing_a_folder_hold_each_slot_one_at_a_time_and_the_one_refused_holds_the_line() {
        let folder = folder("shared");
        let mut one = Slots::new(3, Some(folder.clone()));
        let mut other = Slots::new(3, Some(folder.clone()));
        let two = one
            .take(2, true)
            .expect("the files lock")
            .expect("all are free");
        assert!(
            other.take(2, true).expect("the files lock").is_none(),
            "one slot is left of three"
        );
        assert!(
            one.take(1, true).expect("the files lock").is_none(),
            "the run refused holds the line, and no other takes a slot past it"
        );
        let own = other.take(1, false).expect("nothing locks");
        assert!(
            own.is_some(),
            "a slot not asked of the machine is the run's own"
        );
        one.give_back(two);
        drop(own);
        assert!(
            given(&mut other, 2).is_some_and(|held| held.count() == 2),
            "what it gathered and what came free make the two"
        );
        assert!(
            given(&mut one, 1).is_some(),
            "the line is free once the run holding it was given its slots"
        );
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_run_letting_go_gives_up_the_line_and_what_it_gathered() {
        let folder = folder("let-go");
        let mut one = Slots::new(2, Some(folder.clone()));
        let mut other = Slots::new(2, Some(folder.clone()));
        let held = one
            .take(1, true)
            .expect("the files lock")
            .expect("it is free");
        assert!(other.take(2, true).expect("the files lock").is_none());
        other.let_go();
        assert!(
            given(&mut one, 1).is_some(),
            "the slot it had gathered and the line are another's again"
        );
        drop(held);
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_run_started_under_an_attempt_holding_the_folder_s_slots_shares_none_of_them() {
        let folder = folder("above");
        let mut above = Slots::new(2, shared(Some(folder.clone()), None));
        let all = above.take(2, true).expect("the files lock");
        assert_eq!(all.as_ref().and_then(Held::folder), Some(folder.as_path()));
        let under = shared(Some(folder.clone()), Some(folder.as_os_str()));
        assert_eq!(
            under, None,
            "the attempt above holds what the run would ask for"
        );
        assert!(
            Slots::new(2, under)
                .take(2, true)
                .expect("nothing locks")
                .is_some_and(|held| held.folder().is_none()),
            "so it gives its own, and waits for none the attempt above holds"
        );
        let other = folder.join("other");
        assert_eq!(
            shared(Some(other.clone()), Some(folder.as_os_str())),
            Some(other),
            "a folder no attempt above holds slots of is shared"
        );
        let _ = fs::remove_dir_all(&folder);
    }
}
