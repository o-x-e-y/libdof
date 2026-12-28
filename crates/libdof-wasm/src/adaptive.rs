use std::collections::BTreeMap;

use libdof::adaptive;
use wasm_bindgen::prelude::*;

use crate::layer::Key;

#[wasm_bindgen]
pub struct Adaptive(pub(crate) adaptive::Adaptive);

#[wasm_bindgen]
impl Adaptive {
    /// Returns all leading texts.
    pub fn leading(&self) -> Vec<String> {
        self.0.leading().map(str::to_owned).collect()
    }

    /// Returns all rules as a `Map<string, Key[][]>`, from leading text to swaps.
    pub fn rules(&self) -> JsValue {
        let map = self
            .0
            .rules()
            .iter()
            .map(|(leading, swaps)| {
                let swaps = swaps
                    .iter()
                    .map(|swap| swap.iter().cloned().map(Key::from).collect())
                    .collect::<Vec<Vec<_>>>();
                (leading, swaps)
            })
            .collect::<BTreeMap<_, _>>();

        serde_wasm_bindgen::to_value(&map).unwrap()
    }

    /// Returns what a key on the main layer (e.g. `"a"`) outputs, given the text that was output
    /// before it. The case of that text is ignored.
    pub fn output(&self, history: &str, key: &str) -> Key {
        self.0.output(history, &key.into()).clone().into()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
