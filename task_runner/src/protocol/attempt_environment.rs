// The variable an attempt holding slots a machine shares is started with:
// the folder of those slots. A run started under it, sharing that folder,
// stands on the slots held above and asks the machine for none, which it
// would wait for as long as the attempt above waits for it.
pub const SLOTS_HELD: &str = "TASK_RUNNER_SLOTS_HELD";
