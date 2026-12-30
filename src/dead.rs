//! Code to specify dead keys, which output nothing themselves but change what the next key outputs

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{DofError, DofErrorInner as DErr, Key, Result, dofinitions::SpecialKey};

/// Container for all dead keys in a layout.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ParseDead", into = "ParseDead")]
pub struct Dead {
    keys: BTreeMap<String, DeadKey>,
}

impl Dead {
    /// Create a new Dead struct based on a list of [`DeadKey`](crate::dead::DeadKey)s.
    pub fn new(dead_keys: &[DeadKey]) -> Self {
        let keys = dead_keys
            .iter()
            .map(|k| (k.label().to_owned(), k.clone()))
            .collect();

        Self { keys }
    }

    /// Get the map of all dead keys. This includes ones that aren't on the layout themselves, but
    /// that another dead key leads to.
    pub fn keys(&self) -> &BTreeMap<String, DeadKey> {
        &self.keys
    }

    /// Get all labels
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.keys.keys().map(String::as_str)
    }

    /// Get a particular key based on a label
    pub fn key(&self, label: &str) -> Option<&DeadKey> {
        self.keys.get(label)
    }

    /// Get the amount of dead keys.
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// Returns true if there are no dead keys associated with this layout.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    pub(crate) fn leads_to_itself(&self, label: &str) -> bool {
        let mut seen = BTreeSet::new();
        let mut labels = vec![label];

        while let Some(key) = labels.pop() {
            let rules = self.key(key).into_iter().flat_map(DeadKey::rules);

            for next in rules.filter_map(|(_, output)| output.magic_label()) {
                if next == label {
                    return true;
                }
                if seen.insert(next) {
                    labels.push(next);
                }
            }
        }

        false
    }

    /// Get the keys to press after the dead key with the given label to output a character.
    pub(crate) fn sequences(&self, label: &str, output: char) -> Vec<Vec<Key>> {
        let mut sequences = Vec::new();
        self.add_sequences(label, &Key::Char(output), &[], &mut sequences);
        sequences
    }

    fn add_sequences(
        &self,
        label: &str,
        target: &Key,
        pressed: &[Key],
        sequences: &mut Vec<Vec<Key>>,
    ) {
        let Some(key) = self.key(label) else { return };

        for (trigger, output) in &key.rules {
            let press = |key: &Key| [pressed, std::slice::from_ref(key)].concat();
            let shifted = uppercase(trigger);

            match output {
                // A `Dof` made from a `DofInternal` isn't validated, so it can contain a circle
                Key::Magic { label } if pressed.len() < self.len() => {
                    self.add_sequences(label, target, &press(trigger), sequences)
                }
                _ if output == target => sequences.push(press(trigger)),
                _ if key.output(&shifted).as_ref() == Some(target) => {
                    sequences.push(press(&shifted))
                }
                _ => {}
            }
        }
    }
}

/// A particular dead key. It has a label, which is the name it has in the `.dof` configuration
/// file, and a set of rules which dictate what the key pressed after it outputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeadKey {
    label: String,
    rules: BTreeMap<Key, Key>,
}

impl DeadKey {
    /// Creates a new dead key which has a certain label.
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            rules: Default::default(),
        }
    }

    /// Get the dead key label
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Get all rules on this key, as a map from what the next key outputs on the main layer to what
    /// it outputs after this dead key.
    pub fn rules(&self) -> &BTreeMap<Key, Key> {
        &self.rules
    }

    /// Get the amount of rules on the dead key.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Returns true if there are no rules associated with this dead key.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Get what a key outputs after this dead key. If the result is a [`Key::Magic`], nothing is
    /// output and the dead key with that label applies to the next key press.
    ///
    /// An uppercase letter gives the uppercase version of the output for its lowercase letter, if
    /// that's a single character. Otherwise the output stays the same.
    ///
    /// Returns `None` if there is no rule for the key. The format doesn't specify what happens then.
    pub fn output(&self, key: &Key) -> Option<Key> {
        if let Some(output) = self.rules.get(key) {
            return Some(output.clone());
        }

        let lower = single(key.char_output()?.to_lowercase())?;
        self.rules.get(&Key::Char(lower)).map(uppercase)
    }

    /// Add a rule, replacing any existing rule with the same trigger. The trigger is what the next
    /// key outputs on the main layer, which must be a lowercase character or
    /// [`SpecialKey::Space`]. The output is a character, a word, or a [`Key::Magic`] with the label
    /// of another dead key.
    ///
    /// Whether a character trigger is on the main layer and the other dead key exists is checked when
    /// converting to a [`Dof`](crate::Dof).
    pub fn add_rule(&mut self, trigger: Key, output: Key) -> Result<()> {
        match trigger {
            Key::Char(c) if !c.to_lowercase().eq([c]) => {
                return Err(DErr::DeadTriggerNotLowercase(self.label.clone(), c).into());
            }
            Key::Char(_) | Key::Special(SpecialKey::Space) => {}
            _ => {
                return Err(
                    DErr::InvalidDeadTrigger(self.label.clone(), trigger.to_string()).into(),
                );
            }
        }

        match output {
            Key::Word(_) | Key::Magic { .. } => {}
            Key::Char(c) if !c.is_ascii_whitespace() => {}
            _ => {
                return Err(DErr::InvalidDeadOutput(self.label.clone(), output.to_string()).into());
            }
        }

        self.rules.insert(trigger, output);

        Ok(())
    }
}

fn single(mut chars: impl Iterator<Item = char>) -> Option<char> {
    chars.next().filter(|_| chars.next().is_none())
}

fn uppercase(key: &Key) -> Key {
    key.char_output()
        .and_then(|c| single(c.to_uppercase()))
        .map_or_else(|| key.clone(), Key::Char)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ParseDead(BTreeMap<String, BTreeMap<String, String>>);

// `Key` writes the word `tab` the same way as the tab key
fn unambiguous(key: Key) -> String {
    let s = key.to_string();

    if Key::from(&s) == key {
        s
    } else {
        format!("#{s}")
    }
}

impl From<Dead> for ParseDead {
    fn from(dead: Dead) -> Self {
        let keys = dead
            .keys
            .into_iter()
            .map(|(label, key)| {
                let rules = key
                    .rules
                    .into_iter()
                    .map(|(trigger, output)| (trigger.to_string(), unambiguous(output)))
                    .collect();
                (label, rules)
            })
            .collect();

        ParseDead(keys)
    }
}

impl TryFrom<ParseDead> for Dead {
    type Error = DofError;

    fn try_from(pd: ParseDead) -> Result<Self> {
        let mut dead = Dead::default();

        for (label, rules) in pd.0 {
            let mut key = DeadKey::new(&label);

            for (trigger, output) in rules {
                key.add_rule(trigger.into(), output.into())?;
            }

            dead.keys.insert(label, key);
        }

        Ok(dead)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Key::*;

    fn dead_key(label: &str, rules: &[(&str, &str)]) -> DeadKey {
        let mut key = DeadKey::new(label);
        for (trigger, output) in rules {
            key.add_rule(trigger.into(), output.into()).unwrap();
        }
        key
    }

    fn add_rule(trigger: &str, output: &str) -> Result<()> {
        DeadKey::new("acc").add_rule(trigger.into(), output.into())
    }

    #[test]
    fn parse_dead() {
        let json = r##"{"acc":{"a":"\\*","e":"è","n":"&grave","spc":"`","t":"#tab","w":"word"},"grave":{}}"##;

        let dead = serde_json::from_str::<Dead>(json).expect("Couldn't convert to dead from str");

        let reference = Dead {
            keys: BTreeMap::from([
                (
                    "acc".into(),
                    DeadKey {
                        label: "acc".into(),
                        rules: BTreeMap::from([
                            (Char('a'), Char('*')),
                            (Char('e'), Char('è')),
                            (
                                Char('n'),
                                Magic {
                                    label: "grave".into(),
                                },
                            ),
                            (Special(SpecialKey::Space), Char('`')),
                            (Char('t'), Word("tab".into())),
                            (Char('w'), Word("word".into())),
                        ]),
                    },
                ),
                ("grave".into(), DeadKey::new("grave")),
            ]),
        };

        assert_eq!(dead, reference);
        assert_eq!(serde_json::to_string(&dead).unwrap(), json);
    }

    #[test]
    fn ambiguous_words_round_trip() {
        for word in ["tab", "SPC", "&grave", "@layer", "#tag", "a", "~", "\\~"] {
            let mut key = DeadKey::new("acc");
            key.add_rule(Char('e'), Word(word.into())).unwrap();
            let dead = Dead::new(&[key]);

            let json = serde_json::to_string(&dead).unwrap();
            assert_eq!(serde_json::from_str::<Dead>(&json).unwrap(), dead);
        }
    }

    #[test]
    fn output() {
        let key = dead_key("acc", &[("e", "è"), ("r", "é"), (" ", "`"), ("w", "word")]);

        assert_eq!(key.output(&Char('e')), Some(Char('è')));
        assert_eq!(key.output(&Char('r')), Some(Char('é')));
        assert_eq!(key.output(&Special(SpecialKey::Space)), Some(Char('`')));
        assert_eq!(key.output(&Char('w')), Some(Word("word".into())));
        assert_eq!(key.output(&Char('x')), None);
        assert_eq!(key.output(&Special(SpecialKey::Enter)), None);
    }

    #[test]
    fn output_capitals() {
        let key = dead_key(
            "acc",
            &[
                ("e", "è"),
                ("s", "ß"),
                ("w", "word"),
                ("n", "&grave"),
                ("'", "é"),
                ("i", "ì"),
            ],
        );

        assert_eq!(key.output(&Char('E')), Some(Char('È')));
        assert_eq!(key.output(&Char('S')), Some(Char('ß')));
        assert_eq!(key.output(&Char('W')), Some(Word("word".into())));
        assert_eq!(key.output(&Char('N')), Some("&grave".into()));
        assert_eq!(key.output(&Char('"')), None);
        assert_eq!(key.output(&Char('İ')), None);
        assert_eq!(key.output(&Char('X')), None);
    }

    #[test]
    fn sequences() {
        let dead = Dead::new(&[
            dead_key("acc", &[("e", "ê"), ("n", "&grave"), ("s", "ß")]),
            dead_key("grave", &[("e", "ê"), ("r", "ê"), ("w", "word")]),
        ]);

        assert_eq!(
            dead.sequences("acc", 'ê'),
            [
                vec![Char('e')],
                vec![Char('n'), Char('e')],
                vec![Char('n'), Char('r')]
            ]
        );
        assert_eq!(
            dead.sequences("acc", 'Ê'),
            [
                vec![Char('E')],
                vec![Char('n'), Char('E')],
                vec![Char('n'), Char('R')]
            ]
        );
        assert_eq!(dead.sequences("acc", 'ß'), [[Char('s')]]);
        assert!(dead.sequences("grave", 'w').is_empty());
    }

    #[test]
    fn sequences_end_in_a_circle() {
        let dead = Dead::new(&[
            dead_key("a", &[("b", "&b"), ("e", "è")]),
            dead_key("b", &[("a", "&a")]),
        ]);

        assert!(dead.sequences("a", 'è').contains(&vec![Char('e')]));
    }

    #[test]
    fn invalid_rules() {
        for trigger in ["~", "*", "ret", "word", "@layer", "&grave"] {
            assert_eq!(
                add_rule(trigger, "è"),
                Err(DErr::InvalidDeadTrigger("acc".into(), trigger.into()).into())
            );
        }
        for trigger in ['E', 'É', 'İ'] {
            assert_eq!(
                add_rule(&trigger.to_string(), "è"),
                Err(DErr::DeadTriggerNotLowercase("acc".into(), trigger).into())
            );
        }
        for output in ["~", "*", "spc", "ret", "@layer"] {
            assert_eq!(
                add_rule("e", output),
                Err(DErr::InvalidDeadOutput("acc".into(), output.into()).into())
            );
        }
        assert_eq!(
            DeadKey::new("acc").add_rule(Char('e'), Char(' ')),
            Err(DErr::InvalidDeadOutput("acc".into(), " ".into()).into())
        );
    }

    #[test]
    fn invalid_rules_dont_parse() {
        let err = serde_json::from_str::<Dead>(r#"{"acc": {"E": "È"}}"#).unwrap_err();

        assert_eq!(
            err.to_string(),
            DErr::DeadTriggerNotLowercase("acc".into(), 'E').to_string()
        );
    }
}
