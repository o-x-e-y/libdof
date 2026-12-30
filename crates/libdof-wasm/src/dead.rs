use std::collections::BTreeMap;

use libdof::dead;
use serde::Serialize;
use wasm_bindgen::prelude::*;

use crate::layer::Key;

#[wasm_bindgen]
pub struct Dead(pub(crate) dead::Dead);

#[wasm_bindgen]
impl Dead {
    /// Returns all dead key labels.
    pub fn labels(&self) -> Vec<String> {
        self.0.labels().map(str::to_owned).collect()
    }

    /// Returns a `DeadKey` for the given label, or `undefined`.
    pub fn key(&self, label: &str) -> Option<DeadKey> {
        self.0.key(label).map(|k| DeadKey(k.clone()))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[wasm_bindgen]
pub struct DeadKey(pub(crate) dead::DeadKey);

#[wasm_bindgen]
impl DeadKey {
    pub fn label(&self) -> String {
        self.0.label().to_owned()
    }

    /// Returns all rules as a `Map<string, Key>`, from trigger to output.
    pub fn rules(&self) -> JsValue {
        let map = self
            .0
            .rules()
            .iter()
            .map(|(trigger, output)| (trigger.to_string(), output.clone().into()))
            .collect::<BTreeMap<_, Key>>();

        serde_wasm_bindgen::to_value(&map).unwrap()
    }

    /// Returns what a key (e.g. `"e"`) outputs after this dead key, or `undefined` if there is no
    /// rule for it. A `Key` of kind `"Magic"` is the dead key that applies to the next key press.
    pub fn output(&self, key: &str) -> Option<Key> {
        self.0.output(&key.into()).map(Key::from)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Serialize)]
pub(crate) struct DeadSequence<'a> {
    pub(crate) label: &'a str,
    pub(crate) keys: Vec<Key>,
}
