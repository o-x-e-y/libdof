//! Contains some structs and functions that are used when interacting with the layout, like swapping two keys.

use crate::{
    Dof, DofErrorInner as DE, DofIntermediate, Layer, Result,
    dofinitions::{Finger, Key},
};

/// Represents a (row, column) position on a keyboard. Can be created by `(num, num).into()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Pos {
    row: usize,
    col: usize,
}

impl Pos {
    /// Create a new position based on a layer's row and column indices.
    pub const fn new(row: usize, col: usize) -> Self {
        Self { row, col }
    }

    /// Get the pos's row.
    pub const fn row(&self) -> usize {
        self.row
    }

    /// Get the pos's column.
    pub const fn col(&self) -> usize {
        self.col
    }
}

impl From<(usize, usize)> for Pos {
    fn from((row, col): (usize, usize)) -> Self {
        Self { row, col }
    }
}

/// Represents a layer name along with a row and column on a keyboard. Can also be created by `(name, Pos).into()`
/// or `(name, (row, col)).into()`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyPos {
    /// Name of the layer the keypos refers to
    pub layer: String,
    /// Row, col position of the key on the keyboard.
    pub pos: Pos,
}

impl KeyPos {
    /// Get a new `KeyPos`.
    pub fn new(layer: &str, pos: Pos) -> Self {
        let layer = layer.into();
        Self { layer, pos }
    }

    /// Get the keypos' layer name
    pub fn layer_name(&self) -> &str {
        &self.layer
    }

    /// Get the keypos' pos
    pub const fn pos(&self) -> &Pos {
        &self.pos
    }

    /// Get the keypos's row.
    pub const fn row(&self) -> usize {
        self.pos.row
    }

    /// Get the keypos's column.
    pub const fn col(&self) -> usize {
        self.pos.col
    }
}

impl From<(&str, Pos)> for KeyPos {
    fn from((layer, pos): (&str, Pos)) -> Self {
        let layer = layer.into();
        KeyPos { layer, pos }
    }
}

impl From<(&str, (usize, usize))> for KeyPos {
    fn from((layer, pos): (&str, (usize, usize))) -> Self {
        KeyPos::new(layer, pos.into())
    }
}

impl Layer {
    /// Gets a reference to a key from a particular layer given a row and a column.
    pub fn get_key(&self, pos: Pos) -> Result<&Key> {
        let key = self
            .0
            .get(pos.row)
            .ok_or(DE::InvalidPosition(pos.row, pos.col))?
            .get(pos.col)
            .ok_or(DE::InvalidPosition(pos.row, pos.col))?;

        Ok(key)
    }

    /// Gets a mutable reference to a key from a particular layer given a row and a column.
    pub fn get_key_mut(&mut self, pos: Pos) -> Result<&mut Key> {
        let key = self
            .0
            .get_mut(pos.row)
            .ok_or(DE::InvalidPosition(pos.row, pos.col))?
            .get_mut(pos.col)
            .ok_or(DE::InvalidPosition(pos.row, pos.col))?;

        Ok(key)
    }

    ///Sets a key at a particular position.
    pub fn set_key(&mut self, pos: Pos, key: Key) -> Result<()> {
        *self.get_key_mut(pos)? = key;

        Ok(())
    }
}

impl Dof {
    /// Get every `KeyPos` that matches the given key. This can be multiple keys.
    pub fn get(&self, key: impl Into<Key>) -> Vec<KeyPos> {
        let key = key.into();

        self.keys()
            .into_iter()
            .filter(|dk| dk.output == &key)
            .map(|dk| dk.keypos())
            .collect::<Vec<_>>()
    }

    /// Get all keys for a given `Pos`, one for each layer.
    pub fn tower(&self, pos: impl Into<Pos>) -> Vec<Key> {
        let pos = pos.into();

        self.keys()
            .into_iter()
            .filter(|dk| dk.pos() == pos)
            .map(|dk| dk.output.clone())
            .collect::<Vec<_>>()
    }

    /// Get the finger a key on a certain `Pos` is pressed with.
    pub fn finger(&self, pos: impl Into<Pos>) -> Option<Finger> {
        let Pos { row, col } = pos.into();

        self.fingering().0.get(row)?.get(col).copied()
    }

    /// Swaps two keys on a layout, provided the `KeyPos`es provided are valid. Useful for what it does,
    /// but using this where performance is even remotely important is _strongly discouraged_.
    ///
    /// A character on a hold moves along with its key, and everything else on a hold stays in place.
    /// This returns an error if the character can't move, because there is something else on the
    /// other hold or because the other key is on a different layer. The same goes for a character that
    /// an adaptive swap or dead key needs on the main layer. Swapping a key that doesn't exist is an
    /// error too, even with itself. After an error the layout is the same as before.
    ///
    /// A generated shift layer follows the main layer, until one of its own keys is swapped. From then
    /// on it's a normal layer, which is also saved.
    pub fn swap(&mut self, keypos1: impl Into<KeyPos>, keypos2: impl Into<KeyPos>) -> Result<()> {
        let KeyPos {
            layer: layer_name1,
            pos: pos1,
        } = keypos1.into();

        let KeyPos {
            layer: layer_name2,
            pos: pos2,
        } = keypos2.into();

        let layer = |name: &str| {
            self.layer(name)
                .ok_or_else(|| DE::LayerDoesntExist(name.into()))
        };
        let (layer1, layer2) = (layer(&layer_name1)?, layer(&layer_name2)?);
        let key1 = layer1.get_key(pos1)?.clone();
        let key2 = layer2.get_key(pos2)?.clone();

        let hold = |layer, pos| match self.0.hold.get(layer) {
            Some(hold) => hold.get_key(pos).cloned(),
            None => Ok(Key::Empty),
        };
        let hold1 = hold(&layer_name1, pos1)?;
        let hold2 = hold(&layer_name2, pos2)?;
        let can_move = |hold: &Key| hold.is_char() || hold.is_empty();

        let moves_hold = hold1.is_char() || hold2.is_char();
        if moves_hold && !(layer_name1 == layer_name2 && can_move(&hold1) && can_move(&hold2)) {
            let hold = if hold1.is_char() { hold1 } else { hold2 };
            return Err(DE::HoldCantMove(hold.to_string()).into());
        }

        // Otherwise the layout can't be loaded after saving it
        if layer_name1 != layer_name2 {
            let mut swapped = DofIntermediate::from(self.0.clone());
            for (layer, pos, key) in [(&layer_name1, pos1, &key2), (&layer_name2, pos2, &key1)] {
                if let Some(layer) = swapped.layers.get_mut(layer) {
                    layer.set_key(pos, key.clone())?;
                }
            }
            swapped.validate_adaptive(swapped.main_layer()?)?;
            swapped.validate_dead(swapped.main_layer()?)?;
        }

        // Everything that can fail is above this, so that an error leaves the layout as it was
        for (layer, pos, key) in [(&layer_name1, pos1, key2), (&layer_name2, pos2, key1)] {
            if let Some(layer) = self.0.layers.get_mut(layer) {
                layer.set_key(pos, key)?;
            }
        }

        if moves_hold && let Some(hold) = self.0.hold.get_mut(&layer_name1) {
            hold.set_key(pos1, hold2)?;
            hold.set_key(pos2, hold1)?;
        }

        if self.0.has_generated_shift {
            if layer_name1 == "shift" || layer_name2 == "shift" {
                self.0.has_generated_shift = false;
            } else {
                let shift = DofIntermediate::generate_shift_layer(self.main_layer());
                self.0.layers.insert("shift".into(), shift);
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static MINIMAL: &str = include_str!("../example_dofs/minimal_valid.dof");

    #[test]
    fn get() {
        let buggy = include_str!("../example_dofs/buggy.dof");
        let buggy_json = serde_json::from_str::<Dof>(buggy).expect("couldn't parse json");

        assert_eq!(buggy_json.get(Key::Char('a')), [("main", (1, 5)).into()]);
        assert_eq!(
            buggy_json.get(Key::Transparent),
            [
                ("l2", (2, 0)).into(),
                ("l2s", (2, 0)).into(),
                ("l2s", (2, 2)).into(),
                ("shift", (2, 2)).into()
            ]
        );
    }

    #[test]
    fn swap_main_layer_same_row() {
        let minimal_json = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");

        let mut minimal_clone = minimal_json.clone();

        let swap1 = KeyPos::new("main", (0, 0).into());
        let swap2 = KeyPos::new("main", (0, 9).into());

        minimal_clone
            .swap(swap1.clone(), swap2.clone())
            .expect("couldn't swap because");

        minimal_clone
            .swap(swap1, swap2)
            .expect("couldn't swap because");

        assert_eq!(minimal_json, minimal_clone);
    }

    #[test]
    fn swap_main_layer() {
        let minimal_json = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");

        let mut minimal_clone = minimal_json.clone();

        let swap1 = KeyPos::new("main", (2, 0).into());
        let swap2 = KeyPos::new("main", (1, 10).into());

        minimal_clone
            .swap(swap1.clone(), swap2.clone())
            .expect("couldn't swap because");

        assert_ne!(minimal_json, minimal_clone);

        minimal_clone
            .swap(swap1, swap2)
            .expect("couldn't swap because");

        assert_eq!(minimal_json, minimal_clone);
    }

    #[test]
    fn swap_different_layers() {
        let minimal_json = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");

        let mut minimal_clone = minimal_json.clone();

        let swap1 = KeyPos::new("shift", (2, 0).into());
        let swap2 = KeyPos::new("main", (1, 10).into());

        minimal_clone
            .swap(swap1.clone(), swap2.clone())
            .expect("couldn't swap because");

        assert_eq!(
            minimal_clone.shift_layer().get_key(swap1.pos),
            minimal_json.main_layer().get_key(swap2.pos)
        );
        assert_eq!(
            minimal_clone.main_layer().get_key(swap2.pos),
            minimal_json.shift_layer().get_key(swap1.pos)
        );

        minimal_clone
            .swap(swap1, swap2)
            .expect("couldn't swap because");

        assert_eq!(minimal_json.layers(), minimal_clone.layers());
    }

    #[test]
    fn failed_swap_changes_nothing() {
        let dof = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");

        for (key1, key2) in [
            (("main", (0, 0)), ("nope", (0, 0))),
            (("nope", (0, 0)), ("main", (0, 0))),
            (("main", (0, 0)), ("shift", (9, 9))),
            (("main", (9, 9)), ("shift", (0, 0))),
            (("main", (0, 0)), ("main", (9, 9))),
            (("nope", (0, 0)), ("nope", (0, 1))),
        ] {
            let mut swapped = dof.clone();
            assert!(swapped.swap(key1, key2).is_err());
            assert_eq!(swapped, dof);
        }
    }

    #[test]
    fn swap_keeps_what_rules_need_on_the_main_layer() {
        let dof = serde_json::from_str::<Dof>(
            r#"{
                "name": "Rules",
                "board": "ansi",
                "layers": { "main": ["e o a x"], "nav": ["1 2 3 4"] },
                "adaptive": { "u": ["e o"] },
                "dead": { "acc": { "a": "à" } }
            }"#,
        )
        .expect("couldn't parse json");

        for (col, error) in [
            (0, DE::AdaptiveKeyNotFound("u".into(), "e".into())),
            (2, DE::DeadTriggerNotFound("acc".into(), "a".into())),
        ] {
            for layer in ["nav", "shift"] {
                let mut swapped = dof.clone();
                let result = swapped.swap(("main", (0, col)), (layer, (0, 3)));
                assert_eq!(result.unwrap_err().to_string(), error.to_string());
                assert_eq!(swapped, dof);
            }
        }

        for (key1, key2) in [
            (("main", (0, 3)), ("nav", (0, 0))),
            (("main", (0, 0)), ("main", (0, 2))),
        ] {
            let mut swapped = dof.clone();
            swapped.swap(key1, key2).unwrap();
            let json = serde_json::to_string(&swapped).unwrap();
            assert_eq!(serde_json::from_str::<Dof>(&json).unwrap(), swapped);
        }
    }

    #[test]
    fn invalid_position_is_in_the_error() {
        let dof = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");
        let error = dof.main_layer().get_key(Pos::new(256, 1)).unwrap_err();
        assert!(error.to_string().contains("(256, 1)"), "{error}");
    }

    #[test]
    fn swap_with_generated_shift_layer() {
        let dof = serde_json::from_str::<Dof>(
            r#"{
                "name": "Shift",
                "board": "ansi",
                "layers": { "main": ["a b c"], "nav": ["1 2 3"] },
                "combos": { "shift": { "A B": "y" } },
                "fingering": ["0 1 2"]
            }"#,
        )
        .expect("couldn't parse json");

        for (key1, key2, shift) in [
            (("main", (0, 0)), ("main", (0, 2)), "C B A"),
            (("main", (0, 0)), ("nav", (0, 0)), "! B C"),
            (("nav", (0, 0)), ("nav", (0, 1)), "A B C"),
            (("shift", (0, 0)), ("shift", (0, 2)), "C B A"),
            (("shift", (0, 0)), ("main", (0, 1)), "b B C"),
        ] {
            let mut swapped = dof.clone();
            swapped.swap(key1, key2).unwrap();
            let shift = shift.split(' ').map(Key::from).collect::<Vec<_>>();
            assert_eq!(swapped.shift_layer(), &Layer::from(vec![shift]));

            let json = serde_json::to_string(&swapped).unwrap();
            assert_eq!(serde_json::from_str::<Dof>(&json).unwrap(), swapped);
        }
    }

    #[test]
    fn failed_swap_preserves_layers() {
        let original = serde_json::from_str::<Dof>(MINIMAL).expect("couldn't parse json");
        let main = ("main", (0, 0));
        let shift = ("shift", (0, 0));
        let missing = ("missing", (0, 0));

        for (first, second, error) in [
            (missing, shift, DE::LayerDoesntExist("missing".into())),
            (main, missing, DE::LayerDoesntExist("missing".into())),
            (("main", (0, 10)), shift, DE::InvalidPosition(0, 10)),
            (main, ("shift", (9, 9)), DE::InvalidPosition(9, 9)),
            (
                ("main", (9, 9)),
                missing,
                DE::LayerDoesntExist("missing".into()),
            ),
        ] {
            let mut dof = original.clone();
            assert_eq!(dof.swap(first, second), Err(error.into()));
            assert_eq!(dof, original, "failed swap of {first:?} and {second:?}");
        }
    }

    #[test]
    fn swap_moves_characters_on_a_hold() {
        let dof = serde_json::from_str::<Dof>(
            r#"{
                "name": "Hold",
                "board": "ansi",
                "layers": { "main": ["a b c d"], "nav": ["1 2 3 4"] },
                "hold": { "main": ["x ~ sft ctl"] },
                "fingering": ["0 1 2 3"]
            }"#,
        )
        .expect("couldn't parse json");

        let row = |keys: &str| Layer::from(vec![keys.split(' ').map(Key::from).collect()]);
        let ok = |main: &str, hold: &str| Ok((row(main), row(hold)));
        let swapped = |col1, col2| {
            let mut dof = dof.clone();
            dof.swap(("main", (0, col1)), ("main", (0, col2)))
                .map(|_| (dof.main_layer().clone(), dof.holds()["main"].clone()))
        };

        assert_eq!(swapped(0, 1), ok("b a c d", "~ x sft ctl"));
        assert_eq!(swapped(1, 0), ok("b a c d", "~ x sft ctl"));
        assert_eq!(swapped(2, 3), ok("a b d c", "x ~ sft ctl"));
        assert_eq!(swapped(1, 2), ok("a c b d", "x ~ sft ctl"));
        assert_eq!(swapped(0, 0), ok("a b c d", "x ~ sft ctl"));
        assert_eq!(swapped(0, 2), Err(DE::HoldCantMove("x".into()).into()));

        let mut other_layer = dof.clone();
        assert_eq!(
            other_layer.swap(("nav", (0, 1)), ("main", (0, 0))),
            Err(DE::HoldCantMove("x".into()).into())
        );
        assert_eq!(other_layer, dof);
        assert!(other_layer.swap(("nav", (0, 1)), ("main", (0, 1))).is_ok());
    }
}
