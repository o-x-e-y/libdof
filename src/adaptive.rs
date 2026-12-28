//! Code to specify adaptive swaps, where keys temporarily trade places after certain output

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_with::serde_as;

use crate::{DofError, DofErrorInner as DErr, Key, LayerStrAsRow, Result};

/// Container for all adaptive swaps in a layout. Every rule has a leading text and a list of swaps
/// that apply to the next key press on the main layer when that text was just output.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ParseAdaptive", into = "ParseAdaptive")]
pub struct Adaptive {
    rules: BTreeMap<String, Vec<Vec<Key>>>,
}

impl Adaptive {
    /// Get all rules on the layout, as a map from leading text to swaps.
    pub fn rules(&self) -> &BTreeMap<String, Vec<Vec<Key>>> {
        &self.rules
    }

    /// Get all leading texts
    pub fn leading(&self) -> impl Iterator<Item = &str> {
        self.rules.keys().map(String::as_str)
    }

    /// Get the amount of rules on the layout.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Returns true if there are no adaptive swaps associated with this layout.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Get what a key on the main layer outputs, given the text that was output before it. The case
    /// of that text is ignored. If multiple rules match, only the one with the longest leading text
    /// applies.
    pub fn output<'a>(&'a self, history: &str, key: &'a Key) -> &'a Key {
        let history = lowercase(history);

        self.rules
            .iter()
            .filter(|(leading, _)| history.ends_with(leading.as_str()))
            .max_by_key(|(leading, _)| leading.len())
            .and_then(|(_, swaps)| {
                swaps.iter().find_map(|swap| {
                    let i = swap.iter().position(|k| k == key)?;
                    swap.get((i + 1) % swap.len())
                })
            })
            .unwrap_or(key)
    }

    /// Add a rule, replacing any existing rule with the same leading text. The first argument is
    /// the text leading up to the key press, in lowercase. The second is a list of swaps, where each
    /// key outputs the one after it and the last key outputs the first.
    ///
    /// Whether the keys are on the main layer is checked when converting to a [`Dof`](crate::Dof).
    pub fn add_rule(&mut self, leading: &str, swaps: Vec<Vec<Key>>) -> Result<()> {
        if leading.is_empty() {
            return Err(DErr::EmptyAdaptiveLeading.into());
        }

        if leading != lowercase(leading) {
            return Err(DErr::AdaptiveLeadingNotLowercase(leading.into()).into());
        }

        if let Some(swap) = swaps.iter().find(|swap| swap.len() < 2) {
            let swap = swap.iter().map(Key::to_string).collect();
            return Err(DErr::AdaptiveSwapTooShort(leading.into(), swap).into());
        }

        let keys = swaps.iter().flatten().collect::<Vec<_>>();

        for (i, key) in keys.iter().enumerate() {
            if !key.is_char() {
                return Err(DErr::AdaptiveKeyNotChar(leading.into(), key.to_string()).into());
            }
            if keys[..i].contains(key) {
                return Err(DErr::DuplicateAdaptiveKey(leading.into(), key.to_string()).into());
            }
        }

        self.rules.insert(leading.to_owned(), swaps);

        Ok(())
    }
}

// `str::to_lowercase` turns a final Σ into ς, which wouldn't match a rule for σ
fn lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
struct ParseAdaptive(
    #[serde_as(as = "BTreeMap<_, Vec<LayerStrAsRow>>")] BTreeMap<String, Vec<Vec<Key>>>,
);

impl From<Adaptive> for ParseAdaptive {
    fn from(adaptive: Adaptive) -> Self {
        ParseAdaptive(adaptive.rules)
    }
}

impl TryFrom<ParseAdaptive> for Adaptive {
    type Error = DofError;

    fn try_from(pa: ParseAdaptive) -> Result<Self> {
        let mut adaptive = Adaptive::default();

        for (leading, swaps) in pa.0 {
            adaptive.add_rule(&leading, swaps)?;
        }

        Ok(adaptive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Key::*;

    fn keys(s: &str) -> Vec<Key> {
        s.split_whitespace().map(Key::from).collect()
    }

    fn add_rule(leading: &str, swaps: &[&str]) -> Result<()> {
        Adaptive::default().add_rule(leading, swaps.iter().map(|s| keys(s)).collect())
    }

    #[test]
    fn parse_adaptive() {
        let json = r#"{"'":["l f"],"qu":[],"y":[", u","a \\* 🦀"]}"#;

        let adaptive =
            serde_json::from_str::<Adaptive>(json).expect("Couldn't convert to adaptive from str");

        let reference = Adaptive {
            rules: BTreeMap::from([
                ("'".into(), vec![vec![Char('l'), Char('f')]]),
                ("qu".into(), vec![]),
                (
                    "y".into(),
                    vec![
                        vec![Char(','), Char('u')],
                        vec![Char('a'), Char('*'), Char('🦀')],
                    ],
                ),
            ]),
        };

        assert_eq!(adaptive, reference);
        assert_eq!(serde_json::to_string(&adaptive).unwrap(), json);
    }

    #[test]
    fn swap_two_keys() {
        let mut adaptive = Adaptive::default();
        adaptive.add_rule("u", vec![keys("e o")]).unwrap();

        assert_eq!(adaptive.output("gu", &Char('o')), &Char('e'));
        assert_eq!(adaptive.output("qu", &Char('e')), &Char('o'));
        assert_eq!(adaptive.output("u", &Char('a')), &Char('a'));
        assert_eq!(adaptive.output("ue", &Char('e')), &Char('e'));
        assert_eq!(adaptive.output("", &Char('e')), &Char('e'));
    }

    #[test]
    fn leading_ignores_case() {
        let mut adaptive = Adaptive::default();
        for leading in ["j", "qu", "é", "σ", "'", "🦀"] {
            adaptive.add_rule(leading, vec![keys("e o")]).unwrap();
        }

        for history in ["J", "Qu", "QU", "É", "ΑΣ", "'", "🦀"] {
            assert_eq!(adaptive.output(history, &Char('e')), &Char('o'));
        }
        assert_eq!(adaptive.output("\"", &Char('e')), &Char('e'));
        assert_eq!(adaptive.output("J", &Char('E')), &Char('E'));
    }

    #[test]
    fn rotate_three_keys() {
        let mut adaptive = Adaptive::default();
        adaptive.add_rule("x", vec![keys("a b c")]).unwrap();

        assert_eq!(adaptive.output("x", &Char('a')), &Char('b'));
        assert_eq!(adaptive.output("x", &Char('b')), &Char('c'));
        assert_eq!(adaptive.output("x", &Char('c')), &Char('a'));
    }

    #[test]
    fn longest_leading_wins() {
        let mut adaptive = Adaptive::default();
        adaptive.add_rule("u", vec![keys("e o")]).unwrap();
        adaptive.add_rule("éu", vec![keys("e a")]).unwrap();

        assert_eq!(adaptive.output("éu", &Char('e')), &Char('a'));
        assert_eq!(adaptive.output("éu", &Char('o')), &Char('o'));
        assert_eq!(adaptive.output("eu", &Char('e')), &Char('o'));
    }

    #[test]
    fn invalid_rules() {
        assert_eq!(
            add_rule("", &["e o"]),
            Err(DErr::EmptyAdaptiveLeading.into())
        );
        assert_eq!(
            add_rule("qU", &["e o"]),
            Err(DErr::AdaptiveLeadingNotLowercase("qU".into()).into())
        );
        assert_eq!(
            add_rule("u", &["e o", "a"]),
            Err(DErr::AdaptiveSwapTooShort("u".into(), "a".into()).into())
        );
        assert_eq!(
            add_rule("u", &[""]),
            Err(DErr::AdaptiveSwapTooShort("u".into(), "".into()).into())
        );
        assert_eq!(
            add_rule("u", &["e o e"]),
            Err(DErr::DuplicateAdaptiveKey("u".into(), "e".into()).into())
        );
        assert_eq!(
            add_rule("u", &["e o", "a o"]),
            Err(DErr::DuplicateAdaptiveKey("u".into(), "o".into()).into())
        );

        for key in ["~", "*", "spc", "word", "@layer", "&mgc"] {
            assert_eq!(
                add_rule("u", &[&format!("e {key}")]),
                Err(DErr::AdaptiveKeyNotChar("u".into(), key.into()).into())
            );
        }
    }

    #[test]
    fn invalid_rules_dont_parse() {
        let err = serde_json::from_str::<Adaptive>(r#"{"u": ["e"]}"#).unwrap_err();

        assert_eq!(
            err.to_string(),
            DErr::AdaptiveSwapTooShort("u".into(), "e".into()).to_string()
        );
    }
}
