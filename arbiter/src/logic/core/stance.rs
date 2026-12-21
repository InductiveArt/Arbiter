// A pack's answer to one rule: held, or never, with the reason the language
// cannot break it.
#[derive(Clone, Copy)]
pub enum Stance {
    Held,
    Never(&'static str),
}

// The stances one pack states, each under its rule's name. A rule it does
// not name is open: work the matrix keeps visible, and never a pass.
pub struct Stances(pub &'static [(&'static str, Stance)]);

impl Stances {
    // The stance stated on the rule a name gives; none where it is open.
    pub fn of(&self, rule: &str) -> Option<Stance> {
        let stated = self.0.iter().find(|(name, _)| *name == rule);
        stated.map(|(_, stance)| *stance)
    }
}
