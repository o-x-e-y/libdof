//! What libdof says that keys type, to compare with the programs.

use libdof::{Dof, Keyboard, dofinitions::Key};

/// What a key types after this text, and whether it only repeats the last character.
pub fn press(dof: &Dof, history: &str, key: &Key, shift: bool) -> (Option<char>, bool) {
    let shifted = |key: &Key| {
        let main = dof.main_layer().keys();
        main.zip(dof.shift_layer().keys())
            .find(|(main, _)| *main == key)
            .map_or_else(|| key.shifted(), |(_, shifted)| shifted.clone())
            .char_output()
    };

    match key {
        Key::Magic { label } => {
            // The case is ignored, but only letters have one
            let lower = history.to_lowercase();
            let rules = dof.magic().key(label).unwrap().rules().iter();
            let rule = rules
                .filter(|(lead, _)| lower.ends_with(*lead))
                .max_by_key(|(lead, _)| lead.len());
            let Some((lead, output)) = rule else {
                return (None, false);
            };

            let c = output.chars().next();
            let c = if shift {
                c.and_then(|c| shifted(&Key::Char(c)))
            } else {
                c
            };
            (c, lead == output)
        }
        Key::Special(_) => (Some(' '), false),
        key if shift => (shifted(key), false),
        key => (dof.adaptive().output(history, key).char_output(), false),
    }
}

pub struct Random(pub u64);

impl Random {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}
