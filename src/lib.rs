#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

pub mod adaptive;
pub mod combos;
pub mod dead;
pub mod dofinitions;
pub mod interaction;
pub mod keyboard;
mod macros;
pub mod magic;
pub mod prelude;

use adaptive::Adaptive;
use combos::{Combos, ParseCombos};
use dead::{Dead, DeadKey};
use interaction::{KeyPos, Pos};
use keyboard::{ParseKeyboard, PhysicalKey, PhysicalKeyboard};
use magic::Magic;
use serde::{Deserialize, Serialize};
use serde_with::{DisplayFromStr, serde_as, skip_serializing_none};
use thiserror::Error;

use std::{collections::BTreeMap, num::ParseFloatError};

use dofinitions::*;

/// A struct to represent the dof keyboard layout spec. This struct is useful for interacting with dofs
/// and parsing to/from .dof using [`serde_json`](https://crates.io/crates/serde_json). For converting
/// other formats into dofs, consider taking a look at [`DofIntermediate`](crate::DofIntermediate).
///
/// # Example
///
/// Parsing into dof and getting the name of the layout:
///
/// ```
/// # use serde_json;
/// # use libdof::Dof;
/// # fn p() -> Result<(), Box<dyn std::error::Error>> {
/// let dof_str = include_str!("../example_dofs/minimal_valid.dof");
/// let dof = serde_json::from_str::<Dof>(dof_str)?;
/// let name = dof.name();
/// # Ok(()) }
/// # fn main() { p(); }
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "DofInternal", into = "DofInternal")]
pub struct Dof(DofInternal);

impl Dof {
    /// Get the name of the layout.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Get an optional slice of authors of the layout.
    pub fn authors(&self) -> &[String] {
        &self.0.authors
    }

    /// Get the [`KeyboardType`](crate::dofinitions::KeyboardType) of the layout.
    pub const fn board(&self) -> &PhysicalKeyboard {
        &self.0.board
    }

    /// Get the [`KeyboardType`](crate::dofinitions::KeyboardType) of the layout. `Custom::("")`
    /// if a custom physical keyboard was provided.
    pub fn form_factor(&self) -> FormFactor {
        match &self.0.parsed_board {
            ParseKeyboard::Named(n) => n.clone(),
            _ => FormFactor::Custom("".into()),
        }
    }

    /// Get the optional publication year of the layout.
    pub const fn year(&self) -> Option<u32> {
        self.0.year
    }

    /// Get the optional description of the layout.
    pub fn description(&self) -> Option<&str> {
        self.0.description.as_deref()
    }

    /// Get the optional link of the layout.
    pub fn link(&self) -> Option<&str> {
        self.0.link.as_deref()
    }

    /// Get a slice of [Language](crate::Language) this layout was intended to be used for.
    pub fn languages(&self) -> &[Language] {
        &self.0.languages
    }

    /// Get a map containing the layer names and its corresponding layer on the layout.
    pub fn layers(&self) -> &BTreeMap<String, Layer> {
        &self.0.layers
    }

    /// Get the layout anchor, which specifies the coordinate of the top left corner of the layout compared to
    /// the physical keyboard it's on.
    pub const fn anchor(&self) -> Anchor {
        self.0.anchor
    }

    /// Get the shape of the fingering and layers of the dof
    pub fn shape(&self) -> Shape {
        self.fingering().shape()
    }

    /// Get the fingering of the keyboard, which specifies for each coordinate which finger is supposed to press
    /// what key.
    pub const fn fingering(&self) -> &Fingering {
        &self.0.fingering
    }

    /// If present, get a specified type of fingering that the layout uses.
    pub fn fingering_name(&self) -> Option<&NamedFingering> {
        self.0.fingering_name.as_ref()
    }

    /// Get the main layer of the layout. Contains a call to `expect()` but since creating a
    /// `Dof` without a main layer is impossible, it should never fail.
    pub fn main_layer(&self) -> &Layer {
        self.0
            .layers
            .get("main")
            .expect("Creating a Dof without a main layer should be impossible")
    }

    /// Get the shift layer of the layout. Contains a call to `expect()` but since creating a
    /// `Dof` without a main layer is impossible, it should never fail.
    pub fn shift_layer(&self) -> &Layer {
        self.0
            .layers
            .get("shift")
            .expect("Creating a Dof without a shift layer should be impossible")
    }

    /// Get a specific layer on the keyboard, if it exists.
    pub fn layer(&self, name: &str) -> Option<&Layer> {
        self.0.layers.get(name)
    }

    /// Get the [`Magic`] keys defined on this layout.
    pub fn magic(&self) -> &Magic {
        &self.0.magic
    }

    /// Get the [`Adaptive`] swaps defined on this layout.
    pub fn adaptive(&self) -> &Adaptive {
        &self.0.adaptive
    }

    /// Get the [`Dead`] keys defined on this layout.
    pub fn dead(&self) -> &Dead {
        &self.0.dead
    }

    /// Get every way to type a character with a dead key, as the label of a dead key and the keys to
    /// press after it. Only dead keys on one of the layers are included, so not ones that can only be
    /// reached through another dead key.
    ///
    /// Shift is only used for the last key, and only if it makes a difference.
    pub fn dead_sequences(&self, output: char) -> Vec<(&str, Vec<Key>)> {
        self.dead()
            .labels()
            .filter(|label| {
                self.layers()
                    .values()
                    .flat_map(Layer::keys)
                    .any(|k| k.magic_label() == Some(label))
            })
            .flat_map(|label| {
                let sequences = self.dead().sequences(label, output);
                sequences.into_iter().map(move |keys| (label, keys))
            })
            .collect()
    }

    /// Get what keys do while they're held, for each layer that specifies it. Use
    /// [`hold`](Self::hold) to look up a specific key.
    pub fn holds(&self) -> &BTreeMap<String, Layer> {
        &self.0.hold
    }

    /// Get what a key does while it's held, if that's something else than when it's tapped.
    ///
    /// Holds from the main layer also work while shift is held, and for transparent keys on other
    /// layers.
    pub fn hold(&self, layer: &str, pos: impl Into<Pos>) -> Option<&Key> {
        let pos = pos.into();

        if layer == "main" || layer == "shift" {
            let hold = self.holds().get("main")?.get_key(pos).ok()?;
            return (!hold.is_empty()).then_some(hold);
        }

        // Without a hold of its own, a transparent key does everything that the main layer does
        let holds = self.holds().get(layer).or_else(|| self.layer(layer))?;
        match holds.get_key(pos).ok()? {
            Key::Transparent => self.hold("main", pos),
            hold if self.holds().contains_key(layer) && !hold.is_empty() => Some(hold),
            _ => None,
        }
    }

    /// Get the [`Combos`] defined on this layout.
    pub fn combos(&self) -> &Combos {
        &self.0.combos
    }

    /// Get a vector of keys with metadata for each key attached. This can be useful if you want
    /// to filter or any other way look at a specific set of keys on the keyboard.
    pub fn keys(&self) -> Vec<DescriptiveKey<'_>> {
        self.layers()
            .iter()
            .flat_map(|(name, layer)| {
                layer
                    .rows()
                    .enumerate()
                    .zip(self.0.fingering.rows())
                    .zip(self.0.board.rows())
                    .flat_map(move |(((row, key_row), finger_row), phys_row)| {
                        key_row
                            .iter()
                            .enumerate()
                            .zip(finger_row)
                            .zip(phys_row)
                            .map(move |(((col, key), &finger), phys)| {
                                DescriptiveKey::new(key, name, row, col, finger, phys)
                            })
                    })
            })
            .collect()
    }

    /// Returns a [`DofInner`] which has public fields. This is useful for converting to/from your
    /// own layout data types.
    pub fn into_inner(self) -> DofInternal {
        self.0
    }
}

impl From<DofInternal> for Dof {
    fn from(inner: DofInternal) -> Self {
        Dof(inner)
    }
}

impl From<Dof> for DofInternal {
    fn from(dof: Dof) -> Self {
        dof.0
    }
}

/// Internal struct that represents a dof. Fields on this are public which makes at easier to be
/// able to convert [`Dof`]s to your own data types.
#[serde_as]
#[skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "DofIntermediate", into = "DofIntermediate")]
pub struct DofInternal {
    /// The name of the layout.
    pub name: String,
    /// An optional list of authors of the layout.
    pub authors: Vec<String>,
    /// The list of physical key positions this layout is meant to be used on.
    pub board: PhysicalKeyboard,
    /// The physical keyboard as it was parsed from the [`Dof`] json. This is used internally to be
    /// able to serialize back into the original json.
    pub parsed_board: ParseKeyboard,
    /// The optional publication year of the layout.
    pub year: Option<u32>,
    /// Get the optional description of the layout.
    pub description: Option<String>,
    /// A list of [`Language`](crate::Language) this layout was intended to be used for.
    pub languages: Vec<Language>,
    /// The optional link of the layout.
    pub link: Option<String>,
    /// A map containing the layer names and its corresponding layer on the layout.
    pub layers: BTreeMap<String, Layer>,
    /// The [`Anchor`]ing point of the layout in the keyboard. This specifies the coordinate of the
    /// top left corner of the layout relative to the physical keyboard it's on.
    pub anchor: Anchor,
    /// The [`Magic`] key definition of the layout.
    pub magic: Magic,
    /// The [`Adaptive`] swaps of the layout.
    pub adaptive: Adaptive,
    /// The [`Dead`] keys of the layout.
    pub dead: Dead,
    /// What keys do while they're held, for each layer that specifies it.
    pub hold: BTreeMap<String, Layer>,
    /// The [`Combos`] on this layout.
    pub combos: Combos,
    /// The fingering of the keyboard, which specifies for each coordinate which finger is supposed
    /// to press what key.
    pub fingering: Fingering,
    /// An optional specified type of [`NamedFingering`] that the layout uses.
    pub fingering_name: Option<NamedFingering>,
    /// Whether or not this layout has a shift layer that was generated which is used for
    /// (de)serialization internally.
    pub has_generated_shift: bool,
}

impl TryFrom<DofIntermediate> for DofInternal {
    type Error = DofError;

    fn try_from(mut inter: DofIntermediate) -> std::result::Result<Self, Self::Error> {
        let main_layer = inter.main_layer()?;

        inter.validate_layer_keys(main_layer)?;
        inter.validate_layer_shapes(main_layer)?;
        inter.validate_adaptive(main_layer)?;
        inter.validate_dead(main_layer)?;
        inter.validate_hold(main_layer)?;

        let explicit_fingering = inter.explicit_fingering(main_layer)?;
        let implicit_fingering = match inter.fingering.clone().unwrap_or_default() {
            ParsedFingering::Implicit(f) => Some(f),
            _ => None,
        };

        let has_generated_shift = if !inter.layers.contains_key("shift") {
            inter.layers.insert(
                "shift".into(),
                DofIntermediate::generate_shift_layer(main_layer),
            );
            true
        } else {
            false
        };

        let anchor = match inter.anchor {
            None => inter.board.anchor(),
            Some(a) => a,
        };

        let board = PhysicalKeyboard::try_from(inter.board.clone())?
            .resized(anchor, explicit_fingering.shape())?
            .into_iter()
            .map(|v| {
                v.into_iter()
                    .map(PhysicalKey::normalized)
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
            .into();

        let authors = inter.authors.unwrap_or_default();

        let languages = match inter.languages {
            Some(l) => l
                .into_iter()
                .map(|(lang, weight)| Language::new(&lang, weight))
                .collect::<Vec<_>>(),
            None => vec![Language::default()],
        };

        let combos = match inter.combos {
            Some(combos) => combos.into_pos_layers(&inter.layers)?,
            None => Default::default(),
            // None => Combos(inter.layers.iter()
            //     .map(|(name, _)| (name.to_owned(), vec![]))
            //     .collect())
        };

        let magic = inter.magic.unwrap_or_default();
        let adaptive = inter.adaptive.unwrap_or_default();
        let dead = inter.dead.unwrap_or_default();
        let hold = inter.hold.unwrap_or_default();

        Ok(DofInternal {
            name: inter.name,
            authors,
            board,
            parsed_board: inter.board,
            year: inter.year,
            description: inter.description,
            languages,
            link: inter.link,
            layers: inter.layers,
            anchor,
            magic,
            adaptive,
            dead,
            hold,
            combos,
            fingering: explicit_fingering,
            fingering_name: implicit_fingering,
            has_generated_shift,
        })
    }
}

impl From<DofInternal> for DofIntermediate {
    fn from(mut dof: DofInternal) -> DofIntermediate {
        // Before removing the shift layer, because it can have combos even if it's generated
        let combos = dof.combos.into_parse_combos(&dof.layers);

        if dof.has_generated_shift {
            dof.layers.remove("shift");
        }

        // Always serialise an explicitly-set named fingering, even if it equals the default
        // (Traditional). Omitting it would cause load failures on non-standard / custom boards
        // that cannot derive a fingering from a name. Only omit when no name was ever given AND
        // the per-key data happens to equal the implicit default.
        let fingering = match dof.fingering_name {
            Some(name) => Some(ParsedFingering::Implicit(name)),
            None => {
                let explicit = ParsedFingering::Explicit(dof.fingering);
                if explicit == ParsedFingering::default() {
                    None
                } else {
                    Some(explicit)
                }
            }
        };

        let authors = match dof.authors.len() {
            0 => None,
            _ => Some(dof.authors),
        };

        let languages = match dof.languages.as_slice() {
            [lang] if lang == &Language::default() => None,
            _ => Some(
                dof.languages
                    .into_iter()
                    .map(|l| (l.language, l.weight))
                    .collect(),
            ),
        };

        let anchor = (dof.anchor != dof.parsed_board.anchor()).then_some(dof.anchor);

        let magic = match dof.magic.is_empty() {
            false => Some(dof.magic),
            true => None,
        };

        let adaptive = match dof.adaptive.is_empty() {
            false => Some(dof.adaptive),
            true => None,
        };

        let dead = match dof.dead.keys().values().all(DeadKey::is_empty) {
            false => Some(dof.dead),
            true => None,
        };

        let hold = match dof.hold.is_empty() {
            false => Some(dof.hold),
            true => None,
        };

        DofIntermediate {
            name: dof.name,
            authors,
            board: dof.parsed_board,
            year: dof.year,
            description: dof.description,
            languages,
            link: dof.link,
            layers: dof.layers,
            anchor,
            magic,
            adaptive,
            dead,
            hold,
            combos,
            fingering,
        }
    }
}

#[derive(Debug, Error, PartialEq)]
enum DofErrorInner {
    #[error("This layout is missing a main layer")]
    NoMainLayer,
    #[error("Found these layer keys '{0:?}' however these layers do not actually exist")]
    LayersNotFound(Vec<String>),
    #[error("The shape of these layers: '{0:?}' are not the same as the main layer")]
    IncompatibleLayerShapes(Vec<String>),
    #[error("The layer shapes do not match the fingering shape")]
    IncompatibleFingeringShape,
    #[error("The provided layout + anchor don't fit on the board")]
    LayoutDoesntFit,
    #[error("The anchor provided is bigger than the layout it is used for")]
    AnchorBiggerThanLayout,
    #[error("Combo key provided is empty. If this was intended, provide `~` instead.")]
    EmptyComboKey,

    #[error("Layer {0} containing combo {1} does not exist")]
    UnknownComboLayer(String, String),
    #[error("Combo {0} references key {1} at index {2}, which doesn't exist")]
    InvalidKeyIndex(String, String, usize),

    #[error("Found adaptive swaps without any leading text")]
    EmptyAdaptiveLeading,
    #[error("Leading text '{0}' of the adaptive swaps must be lowercase")]
    AdaptiveLeadingNotLowercase(String),
    #[error("Adaptive swap '{1}' after '{0}' needs at least two keys")]
    AdaptiveSwapTooShort(String, String),
    #[error("Key '{1}' in the adaptive swaps after '{0}' doesn't output a single character")]
    AdaptiveKeyNotChar(String, String),
    #[error("Key '{1}' appears more than once in the adaptive swaps after '{0}'")]
    DuplicateAdaptiveKey(String, String),
    #[error("Key '{1}' in the adaptive swaps after '{0}' is not on the main layer")]
    AdaptiveKeyNotFound(String, String),
    #[error("Key '{1}' in the adaptive swaps after '{0}' is on the main layer more than once")]
    AmbiguousAdaptiveKey(String, String),

    #[error("Trigger '{1}' of dead key '{0}' is not a character or space")]
    InvalidDeadTrigger(String, String),
    #[error("Trigger '{1}' of dead key '{0}' must be lowercase")]
    DeadTriggerNotLowercase(String, char),
    #[error("Trigger '{1}' of dead key '{0}' is not on the main layer")]
    DeadTriggerNotFound(String, String),
    #[error("Output '{1}' of dead key '{0}' is not a character, word or dead key")]
    InvalidDeadOutput(String, String),
    #[error("Output '{1}' of dead key '{0}' is not in `dead`")]
    UnknownDeadKey(String, String),
    #[error("Dead key '{0}' leads back to itself")]
    DeadKeyCircle(String),
    #[error("Label '{0}' is used for both a magic key and a dead key")]
    MagicAndDeadLabel(String),

    #[error(
        "Holds can't be on the shift layer, the ones on the main layer also work while shift is held"
    )]
    HoldOnShiftLayer,
    #[error("Found holds for the layer '{0}', which doesn't exist")]
    UnknownHoldLayer(String),
    #[error("The shape of the holds on the layer '{0}' is not the same as the main layer")]
    IncompatibleHoldShape(String),
    #[error("Key '{1}' on the layer '{0}' can't be used on a hold")]
    InvalidHold(String, String),
    #[error("Can't move '{0}' along with its key, because it's on a hold that can't be swapped")]
    HoldCantMove(String),

    #[error("Couldn't parse Finger from '{0}'")]
    FingerParseError(String),
    #[error("Can't combine form factor '{0}' with fingering '{1}'")]
    UnsupportedKeyboardFingeringCombo(FormFactor, NamedFingering),
    #[error("Default fingering only exists for known keyboards: ansi, iso, ortho and colstag")]
    FingeringForCustomKeyboard,

    #[error("Couldn't parse physical key from '{0}' because a float couldn't be parsed")]
    KeyParseError(String),
    #[error("Couldn't parse physical key because the string is empty")]
    EmptyPhysKey,
    #[error("Expected 2, 3 or 4 values in physical key definition, found {0} for '{1}'")]
    ValueAmountError(usize, String),
    #[error("Form factor '{0}' does not match a default physical keyboard.")]
    UnknownKeyboardType(FormFactor),

    #[error("the provided layer name '{0}' is invalid")]
    LayerDoesntExist(String),
    #[error("the given position ({0}, {1}) is not available on the keyboard")]
    InvalidPosition(usize, usize),

    #[error("{0}")]
    Infallible(#[from] std::convert::Infallible),
    #[error("{0}")]
    ParseFloatError(#[from] std::num::ParseFloatError),
    #[error("{0}")]
    ParseIntError(#[from] std::num::ParseIntError),

    #[error("{0}")]
    Custom(String),
}

use DofErrorInner as DErr;

type Result<T> = std::result::Result<T, DofError>;

/// The main error struct of the library. Internally it uses a Box containing [`DofErrorInner`](crate::DofErrorInner)
/// to save space.
#[derive(Debug, Error, PartialEq)]
#[error("{0}")]
pub struct DofError(#[source] Box<DofErrorInner>);

impl DofError {
    /// Allows users of the crate to create their own error messages if needed.
    pub fn custom(msg: &str) -> Self {
        DofError(Box::new(DErr::Custom(msg.into())))
    }
}

impl From<DofErrorInner> for DofError {
    fn from(value: DofErrorInner) -> Self {
        Self(Box::new(value))
    }
}

impl From<ParseFloatError> for DofError {
    fn from(value: ParseFloatError) -> Self {
        DErr::ParseFloatError(value).into()
    }
}

/// Used to represent the language(s) a layout is optimized for, containing the name of a language
/// as well as a weight, the latter being useful for layouts that are made for a combination of
/// languages with some amount of % split.
///
/// The Default implementation of Language is English with weight 100.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Language {
    /// Language
    pub language: String,
    /// Weight of the language, meaning how important it is compared to possible other languages in
    /// the `Dof`.
    pub weight: usize,
}

impl Default for Language {
    fn default() -> Self {
        Language {
            language: "English".into(),
            weight: 100,
        }
    }
}

impl Language {
    /// Create a new language
    pub fn new(language: &str, weight: usize) -> Self {
        let language = language.into();
        Self { language, weight }
    }

    /// Presets the weight to be 100, small shorthand for when you only need one language though in theory
    /// you could use two of these languages to represent a `(100 + 100) / 2 = 50%` split.
    pub fn only(language: &str) -> Self {
        Self {
            language: language.into(),
            weight: 100,
        }
    }
}

/// Overarching trait for any type that contains a `Vec<Vec<K>>` represinting one aspect of
/// a keyboard(layout). In libdof these are `Layer` and `Fingering`, but this could also be
/// implemented for a heatmap type or a physical keyboard for example.
pub trait Keyboard {
    /// A type representing a key.
    type K: Clone;

    /// Get an iterator over each row of the keyboard.
    fn rows(&self) -> impl Iterator<Item = &Vec<Self::K>> {
        self.inner().iter()
    }

    /// Get an iterator over the individual keys of the keyboard.
    fn keys(&self) -> impl Iterator<Item = &Self::K> {
        self.rows().flatten()
    }

    /// Get the shape of the keyboard.
    fn shape(&self) -> Shape {
        self.rows().map(|r| r.len()).collect::<Vec<_>>().into()
    }

    /// Get the amount of rows of the keyboard.
    fn row_count(&self) -> usize {
        self.rows().count()
    }

    /// Get a reference to the inner rows of the keyboard.
    fn inner(&self) -> &[Vec<Self::K>];

    /// Convert into underlying vectors of the keyboard.
    fn into_inner(self) -> Vec<Vec<Self::K>>;

    /// For each row of the keyboard, checks whether or not it's smaller or equal to the given
    /// shape's row.
    fn fits_in(&self, shape: &Shape) -> bool {
        self.shape().fits_in(shape)
    }

    /// Given a specific keyboard, an [`Anchor`](crate::Anchor) and the [`Shape`](crate::Shape),
    /// resize to the given shape. Returns an error if the shape is bigger than the provided keyboard.
    fn resized(&self, Anchor(x, y): Anchor, desired_shape: Shape) -> Result<Vec<Vec<Self::K>>> {
        let (offset_x, offset_y) = (x as usize, y as usize);

        let anchor_resized = self
            .inner()
            .get(offset_y..)
            .ok_or(DErr::AnchorBiggerThanLayout)?
            .iter()
            .map(|r| r.get(offset_x..).ok_or(DErr::AnchorBiggerThanLayout.into()))
            .collect::<Result<Vec<_>>>()?;

        if desired_shape.row_count() > anchor_resized.len() {
            return Err(DErr::LayoutDoesntFit.into());
        }

        anchor_resized
            .into_iter()
            .zip(desired_shape.into_inner())
            .map(|(row, shape_size)| {
                row.get(..shape_size)
                    .ok_or(DErr::LayoutDoesntFit.into())
                    .map(|v| v.to_vec())
            })
            .collect::<Result<Vec<_>>>()
    }
}

/// Struct that represents the fingering of each layout. It is an abstraction over `Vec<Vec<Finger>>`.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fingering(#[serde_as(as = "Vec<FingeringStrAsRow>")] Vec<Vec<Finger>>);

impl Keyboard for Fingering {
    type K = Finger;

    fn inner(&self) -> &[Vec<Self::K>] {
        &self.0
    }

    fn into_inner(self) -> Vec<Vec<Self::K>> {
        self.0
    }
}

impl From<Vec<Vec<Finger>>> for Fingering {
    fn from(f: Vec<Vec<Finger>>) -> Self {
        Self(f)
    }
}

keyboard_conv!(Finger, FingeringStrAsRow);

/// Abstraction over the way an actual .dof file is allowed to represent the fingering of a layout, being either
/// explicit through providing a list of fingerings for each key, or implicit, by providing a name.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    untagged,
    expecting = "expected the name of a fingering like `angle`, or rows with a finger like `LP` or `0` for each key"
)]
pub enum ParsedFingering {
    /// Covers the case where fingering is specified explicitly for each key
    Explicit(Fingering),
    /// Covers the case where fingering is specified implicitly, by providing a name like `traditional`,
    /// `standard` or `angle`
    Implicit(#[serde_as(as = "DisplayFromStr")] NamedFingering),
}

impl Default for ParsedFingering {
    fn default() -> Self {
        Self::Implicit(Default::default())
    }
}

/// An abstraction of `Vec<Vec<Key>>` to represent a layer on a layout.
#[serde_as]
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layer(#[serde_as(as = "Vec<LayerStrAsRow>")] Vec<Vec<Key>>);

impl Keyboard for Layer {
    type K = Key;

    fn inner(&self) -> &[Vec<Self::K>] {
        &self.0
    }

    fn into_inner(self) -> Vec<Vec<Self::K>> {
        self.0
    }
}

impl From<Vec<Vec<Key>>> for Layer {
    fn from(f: Vec<Vec<Key>>) -> Self {
        Self(f)
    }
}

keyboard_conv!(Key, LayerStrAsRow);

/// An anchor represents where the top left key on a `Dof` is compared to where it would be on a physical
/// keyboard. For example, if you were to provide a 3x10 raster of letters but would like this applied to an
/// ANSI keyboard, the `Anchor` would be (1, 1), as the top left corner of the `Dof` (being where qwerty `q`
/// is) would need to be shifted one left and one up to be in the top left corner of the physical keyboard.
/// Therefore, the default value of an anchor is dependent on the physical keyboard it is applied to.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Anchor(u8, u8);

impl Anchor {
    /// Create a new anchor
    pub const fn new(x: u8, y: u8) -> Self {
        Anchor(x, y)
    }

    /// Return the x coordinate as usize
    pub const fn x(&self) -> usize {
        self.0 as usize
    }

    /// Return the y coordinate as usize
    pub const fn y(&self) -> usize {
        self.1 as usize
    }
}

/// A Key with metadata attached. These are produced by calling [`Dof::keys()`](crate::Dof::keys()).
#[derive(Clone, Debug, PartialEq)]
pub struct DescriptiveKey<'a> {
    output: &'a Key,
    layer: &'a str,
    pos: Pos,
    finger: Finger,
    phys: &'a PhysicalKey,
}

impl<'a> DescriptiveKey<'a> {
    /// Create a new DescriptiveKey.
    fn new(
        output: &'a Key,
        layer: &'a str,
        row: usize,
        col: usize,
        finger: Finger,
        physical_pos: &'a PhysicalKey,
    ) -> Self {
        let pos = Pos::new(row, col);
        Self {
            output,
            layer,
            pos,
            finger,
            phys: physical_pos,
        }
    }

    /// Get the [`KeyPos`](crate::interaction::KeyPos) of a certain key, containing the layer name as well
    /// its row and column coordinates.
    pub fn keypos(&self) -> KeyPos {
        KeyPos::new(self.layer, self.pos)
    }

    /// Get the key's row and column.
    pub const fn pos(&self) -> Pos {
        self.pos
    }

    /// Get the key's row.
    pub const fn row(&self) -> usize {
        self.pos.row()
    }

    /// Get the key's column.
    pub const fn col(&self) -> usize {
        self.pos.col()
    }

    /// Get the finger the key is supposed to be pressed with.
    pub const fn finger(&self) -> Finger {
        self.finger
    }

    /// Get the key's output.
    pub const fn output(&self) -> &Key {
        self.output
    }

    /// Get the key's physical location
    pub const fn physical_pos(&self) -> &PhysicalKey {
        self.phys
    }

    /// Get the name of the layer of the key.
    pub fn layer_name(&self) -> &str {
        self.layer
    }

    /// Check if the key is on a certain finger.
    pub const fn is_on_finger(&self, finger: Finger) -> bool {
        (self.finger as u8) == (finger as u8)
    }

    /// Check if the key is on any of the provided fingers.
    pub fn is_on_fingers(&self, fingers: &[Finger]) -> bool {
        fingers.contains(&self.finger)
    }

    /// Check if the key is on left hand, including left thumb.
    pub const fn is_on_left_hand(&self) -> bool {
        self.finger.is_on_left_hand()
    }

    /// Check if the key is on left hand, including left thumb.
    pub const fn is_on_right_hand(&self) -> bool {
        self.finger.is_on_right_hand()
    }

    /// Check if the key is on a specific layer.
    pub fn is_on_layer(&self, layer: &str) -> bool {
        self.layer == layer
    }

    /// Check if the key is of type [`Key::Char`](crate::dofinitions::Key::Char) which outputs
    /// a single character.
    pub const fn is_char_key(&self) -> bool {
        self.output.is_char()
    }

    /// Check if the key is of type [`Key::Word`](crate::dofinitions::Key::Word) which outputs a specific
    /// string.
    pub const fn is_word_key(&self) -> bool {
        self.output.is_word()
    }

    /// Check if the key is of type [`Key::Empty`](crate::dofinitions::Key::Empty) which doesn't output
    /// anything.
    pub const fn is_empty_key(&self) -> bool {
        self.output.is_empty()
    }

    /// Check if the key is of type [`Key::Transparent`](crate::dofinitions::Key::Char) which outputs
    /// whatever it is the main layer outputs in that position.
    pub const fn is_transparent_key(&self) -> bool {
        self.output.is_transparent()
    }

    /// Check if the key is of type [`Key::Layer`](crate::dofinitions::Key::Layer) which holds the name.
    /// of a layer on the layout
    pub const fn is_layer_key(&self) -> bool {
        self.output.is_layer()
    }

    /// Get the output if the key is of type [`Key::Char`](crate::dofinitions::Key::Char).
    pub const fn char_output(&self) -> Option<char> {
        self.output.char_output()
    }

    /// Get the output if the key is of type [`Key::Word`](crate::dofinitions::Key::Word).
    pub fn word_output(&self) -> Option<&str> {
        self.output.word_output()
    }

    /// Get the layer name if the key is of type [`Key::Layer`](crate::dofinitions::Key::Layer).
    pub fn layer_output(&self) -> Option<&str> {
        self.output.layer_label()
    }

    /// Get the label if the key is of type [`Key::Magic`](crate::dofinitions::Key::Magic). It can be
    /// of a magic key or a dead key.
    pub fn magic_label(&self) -> Option<&str> {
        self.output.magic_label()
    }
}

/// Main struct to use for parsing, and a more or less literal interpretation of what a .dof file can contain.
/// As its fields are public, this can also be useful for implementing `TryFrom<Type> for Dof` because at the
/// end of that function you can call `intermediate.try_into()` to handle all validation for you.
#[allow(missing_docs)]
#[serde_as]
#[skip_serializing_none]
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DofIntermediate {
    pub name: String,
    pub authors: Option<Vec<String>>,
    pub board: ParseKeyboard,
    pub year: Option<u32>,
    pub description: Option<String>,
    pub languages: Option<BTreeMap<String, usize>>,
    pub link: Option<String>,
    pub layers: BTreeMap<String, Layer>,
    pub anchor: Option<Anchor>,
    pub magic: Option<Magic>,
    pub adaptive: Option<Adaptive>,
    pub dead: Option<Dead>,
    pub hold: Option<BTreeMap<String, Layer>>,
    // pub alt_fingerings: Option<Vec<String>>,
    pub combos: Option<ParseCombos>,
    pub fingering: Option<ParsedFingering>,
}

impl DofIntermediate {
    /// Get the main layer if it exists. If it doesn't return a `NoMainLayer` error.
    pub fn main_layer(&self) -> Result<&Layer> {
        self.layers.get("main").ok_or(DErr::NoMainLayer.into())
    }

    /// If not provided, will generate a default shift layer with some sane defaults. This is useful
    /// if your shift layer isn't doing anything special. The defaults are:
    /// * Letters are uppercased, unless their uppercase version spans multiple characters,
    /// * Symbols and numbers are given their qwerty uppercase. This means that `7` becomes `&`, `'`
    ///   becomes `"`, `[` becomes `{`, etc,
    /// * Special keys become Transparent.
    ///
    /// **Words are unaffected!** This means that if you would like Word keys to output something different,
    /// you must specify a custom shift layer.
    pub fn generate_shift_layer(main: &Layer) -> Layer {
        main.0
            .iter()
            .map(|row| row.iter().map(|k| k.shifted()).collect::<Vec<_>>())
            .collect::<Vec<_>>()
            .into()
    }

    /// Validation check to see if the layers the [`Key::Layer`](crate::dofinitions::Key::Layer)
    /// keys on the main layer, on holds and in one-shot keys point to layers that actually exist.
    pub fn validate_layer_keys(&self, main: &Layer) -> Result<()> {
        let holds = self.hold.iter().flat_map(BTreeMap::values);
        let layer_keys = main
            .keys()
            .chain(holds.flat_map(Layer::keys))
            .filter_map(Key::layer_label);
        let one_shot = self
            .layers
            .values()
            .flat_map(Layer::keys)
            .filter_map(|k| match k {
                Key::OneShot(OneShot::Layer { label }) => Some(label.as_str()),
                _ => None,
            });
        let layers_dont_exist = layer_keys
            .chain(one_shot)
            // Without a shift layer, one is generated later
            .filter(|label| *label != "shift" && !self.layers.contains_key(*label))
            .map(String::from)
            .collect::<Vec<_>>();

        if layers_dont_exist.is_empty() {
            Ok(())
        } else {
            Err(DErr::LayersNotFound(layers_dont_exist).into())
        }
    }

    /// Validation check to see if all layers are the same shape as the main layer.
    pub fn validate_layer_shapes(&self, main: &Layer) -> Result<()> {
        let main_shape = main.shape();

        let incompatible_shapes = self
            .layers
            .iter()
            .map(|(name, l)| (name, l.shape()))
            .filter(|(_, shape)| shape != &main_shape)
            .map(|(name, _)| name.clone())
            .collect::<Vec<_>>();

        if incompatible_shapes.is_empty() {
            Ok(())
        } else {
            Err(DErr::IncompatibleLayerShapes(incompatible_shapes).into())
        }
    }

    /// Validation check to see if all keys in the adaptive swaps are on the main layer exactly once.
    pub fn validate_adaptive(&self, main: &Layer) -> Result<()> {
        let rules = self.adaptive.iter().flat_map(Adaptive::rules);

        for (leading, swaps) in rules {
            for key in swaps.iter().flatten() {
                match main.keys().filter(|k| *k == key).count() {
                    0 => {
                        return Err(
                            DErr::AdaptiveKeyNotFound(leading.clone(), key.to_string()).into()
                        );
                    }
                    1 => {}
                    _ => {
                        return Err(
                            DErr::AmbiguousAdaptiveKey(leading.clone(), key.to_string()).into()
                        );
                    }
                }
            }
        }

        Ok(())
    }

    /// Validation check to see if the labels of dead keys aren't used for magic keys, all their
    /// triggers except space are on the main layer, and the dead keys they lead to exist and don't
    /// form a circle.
    pub fn validate_dead(&self, main: &Layer) -> Result<()> {
        let Some(dead) = &self.dead else {
            return Ok(());
        };

        for (label, key) in dead.keys() {
            if self.magic.as_ref().is_some_and(|m| m.key(label).is_some()) {
                return Err(DErr::MagicAndDeadLabel(label.clone()).into());
            }

            for (trigger, output) in key.rules() {
                if *trigger != Key::Special(SpecialKey::Space) && !main.keys().any(|k| k == trigger)
                {
                    return Err(
                        DErr::DeadTriggerNotFound(label.clone(), trigger.to_string()).into(),
                    );
                }
                if output.magic_label().is_some_and(|l| dead.key(l).is_none()) {
                    return Err(DErr::UnknownDeadKey(label.clone(), output.to_string()).into());
                }
            }

            if dead.leads_to_itself(label) {
                return Err(DErr::DeadKeyCircle(label.clone()).into());
            }
        }

        Ok(())
    }

    /// Validation check to see if the holds are on existing layers other than shift, have the same
    /// shape as the main layer and only contain characters, special keys and layer keys.
    pub fn validate_hold(&self, main: &Layer) -> Result<()> {
        for (name, hold) in self.hold.iter().flatten() {
            if name == "shift" {
                return Err(DErr::HoldOnShiftLayer.into());
            }
            if !self.layers.contains_key(name) {
                return Err(DErr::UnknownHoldLayer(name.clone()).into());
            }
            if hold.shape() != main.shape() {
                return Err(DErr::IncompatibleHoldShape(name.clone()).into());
            }

            let is_valid = |key: &Key| match key {
                Key::Empty | Key::Char(_) | Key::Layer { .. } => true,
                Key::Special(special) => *special != SpecialKey::Repeat,
                Key::Transparent => name != "main",
                Key::Word(_) | Key::Magic { .. } | Key::OneShot(_) => false,
            };
            if let Some(key) = hold.keys().find(|key| !is_valid(key)) {
                return Err(DErr::InvalidHold(name.clone(), key.to_string()).into());
            }
        }

        Ok(())
    }

    /// Validation check to see if the provided fingering has the same shape as the main layer.
    /// If left implicit (by leaving just a name of a fingering, like `traditional` or `angle`)
    /// will try to generate a fingering with the same shape as the main layer.
    pub fn explicit_fingering(&self, main: &Layer) -> Result<Fingering> {
        use ParsedFingering::*;

        let d = Default::default();
        let fingering = match &self.fingering {
            Some(f) => f,
            None => &d,
        };

        match fingering {
            Explicit(f) if f.shape() == main.shape() => Ok(f.clone()),
            Explicit(_) => Err(DErr::IncompatibleFingeringShape.into()),
            Implicit(named) => {
                let fingering = self.board.fingering(named)?;

                let anchor = match self.anchor {
                    Some(a) => a,
                    None => self.board.anchor(),
                };

                fingering.resized(anchor, main.shape()).map(Into::into)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use keyboard::{RelativeKey, RelativeKeyboard};

    use crate::magic::MagicKey;

    use super::*;

    #[test]
    fn no_main_layer() {
        let minimal_test = DofIntermediate {
            name: "Qwerty".into(),
            authors: None,
            board: ParseKeyboard::Named(FormFactor::Ansi),
            year: None,
            description: None,
            languages: Default::default(),
            link: None,
            anchor: None,
            layers: BTreeMap::new(),
            fingering: Some(ParsedFingering::Implicit(NamedFingering::Angle)),
            combos: None,
            magic: None,
            adaptive: None,
            dead: None,
            hold: None,
        };

        let v = DofInternal::try_from(minimal_test);

        assert_eq!(v, Err(DofError::from(DErr::NoMainLayer)));
    }

    #[test]
    fn parse_minimal() {
        let minimal_json = include_str!("../example_dofs/minimal_parsable.dof");

        let minimal_test = DofIntermediate {
            name: "Qwerty".into(),
            authors: None,
            board: ParseKeyboard::Named(FormFactor::Ansi),
            year: None,
            description: None,
            languages: None,
            link: None,
            anchor: None,
            layers: BTreeMap::new(),
            fingering: None,
            combos: None,
            magic: None,
            adaptive: None,
            dead: None,
            hold: None,
        };

        let dof_minimal = serde_json::from_str::<DofIntermediate>(minimal_json)
            .expect("couldn't parse implicit json");

        assert_eq!(dof_minimal, minimal_test);
    }

    #[test]
    fn minimal_succesful_dof() {
        use Finger::*;
        use Key::*;

        let minimal_json = include_str!("../example_dofs/minimal_valid.dof");

        let d = serde_json::from_str::<Dof>(minimal_json).expect("Couldn't serialize as Dof");

        let d_manual = DofInternal {
            name: "Qwerty".into(),
            authors: Vec::new(),
            board: PhysicalKeyboard::try_from(ParseKeyboard::Named(FormFactor::Ansi))
                .unwrap()
                .resized(FormFactor::Ansi.anchor(), vec![10, 11, 10].into())
                .unwrap()
                .into(),
            parsed_board: ParseKeyboard::Named(FormFactor::Ansi),
            year: None,
            description: None,
            languages: vec![Default::default()],
            link: None,
            anchor: Anchor::new(1, 1),
            layers: BTreeMap::from_iter([
                (
                    "main".into(),
                    vec![
                        vec![
                            Char('q'),
                            Char('w'),
                            Char('e'),
                            Char('r'),
                            Char('t'),
                            Char('y'),
                            Char('u'),
                            Char('i'),
                            Char('o'),
                            Char('p'),
                        ],
                        vec![
                            Char('a'),
                            Char('s'),
                            Char('d'),
                            Char('f'),
                            Char('g'),
                            Char('h'),
                            Char('j'),
                            Char('k'),
                            Char('l'),
                            Char(';'),
                            Char('\''),
                        ],
                        vec![
                            Char('z'),
                            Char('x'),
                            Char('c'),
                            Char('v'),
                            Char('b'),
                            Char('n'),
                            Char('m'),
                            Char(','),
                            Char('.'),
                            Char('/'),
                        ],
                    ]
                    .into(),
                ),
                (
                    "shift".into(),
                    Layer(vec![
                        vec![
                            Char('Q'),
                            Char('W'),
                            Char('E'),
                            Char('R'),
                            Char('T'),
                            Char('Y'),
                            Char('U'),
                            Char('I'),
                            Char('O'),
                            Char('P'),
                        ],
                        vec![
                            Char('A'),
                            Char('S'),
                            Char('D'),
                            Char('F'),
                            Char('G'),
                            Char('H'),
                            Char('J'),
                            Char('K'),
                            Char('L'),
                            Char(':'),
                            Char('\"'),
                        ],
                        vec![
                            Char('Z'),
                            Char('X'),
                            Char('C'),
                            Char('V'),
                            Char('B'),
                            Char('N'),
                            Char('M'),
                            Char('<'),
                            Char('>'),
                            Char('?'),
                        ],
                    ]),
                ),
            ]),
            combos: Default::default(),
            magic: Default::default(),
            adaptive: Default::default(),
            dead: Default::default(),
            hold: Default::default(),
            fingering: {
                vec![
                    vec![LP, LR, LM, LI, LI, RI, RI, RM, RR, RP],
                    vec![LP, LR, LM, LI, LI, RI, RI, RM, RR, RP, RP],
                    vec![LR, LM, LI, LI, LI, RI, RI, RM, RR, RP],
                ]
                .into()
            },
            fingering_name: Some(NamedFingering::Angle),
            has_generated_shift: true,
        };

        assert_eq!(d, Dof(d_manual));

        let reconvert_json =
            serde_json::to_string_pretty(&d).expect("Couldn't reconvert to json value");

        println!("{reconvert_json}")
    }

    #[test]
    fn parse_aptmak() {
        use Finger::*;
        use Key::*;

        let aptmak_json = include_str!("../example_dofs/aptmak.dof");

        let d = serde_json::from_str::<Dof>(aptmak_json).expect("Couldn't serialize as Dof");

        let d_manual = DofInternal {
            name: "Aptmak".into(),
            authors: Vec::new(),
            board: PhysicalKeyboard::try_from(ParseKeyboard::Named(FormFactor::Colstag))
                .unwrap()
                .resized(FormFactor::Colstag.anchor(), vec![10, 10, 10, 6].into())
                .unwrap()
                .into(),
            parsed_board: ParseKeyboard::Named(FormFactor::Colstag),
            year: None,
            description: None,
            languages: vec![Default::default()],
            link: None,
            anchor: FormFactor::Colstag.anchor(),
            layers: BTreeMap::from_iter([
                (
                    "main".into(),
                    vec![
                        vec![
                            Char('v'),
                            Char('w'),
                            Char('f'),
                            Char('p'),
                            Char('b'),
                            Char('j'),
                            Char('l'),
                            Char('u'),
                            Char('y'),
                            Char('\''),
                        ],
                        vec![
                            Char('r'),
                            Char('s'),
                            Char('t'),
                            Char('h'),
                            Char('k'),
                            Char('x'),
                            Char('n'),
                            Char('a'),
                            Char('i'),
                            Char('o'),
                        ],
                        vec![
                            Char(';'),
                            Char('c'),
                            Char('g'),
                            Char('d'),
                            Char('q'),
                            Char('z'),
                            Char('m'),
                            Char(','),
                            Char('.'),
                            Char('/'),
                        ],
                        vec![
                            Empty,
                            Special(SpecialKey::Space),
                            Empty,
                            Empty,
                            Char('e'),
                            Empty,
                        ],
                    ]
                    .into(),
                ),
                (
                    "shift".into(),
                    vec![
                        vec![
                            Char('V'),
                            Char('W'),
                            Char('F'),
                            Char('P'),
                            Char('B'),
                            Char('J'),
                            Char('L'),
                            Char('U'),
                            Char('Y'),
                            Char('"'),
                        ],
                        vec![
                            Char('R'),
                            Char('S'),
                            Char('T'),
                            Char('H'),
                            Char('K'),
                            Char('X'),
                            Char('N'),
                            Char('A'),
                            Char('I'),
                            Char('O'),
                        ],
                        vec![
                            Char(':'),
                            Char('C'),
                            Char('G'),
                            Char('D'),
                            Char('Q'),
                            Char('Z'),
                            Char('M'),
                            Char('<'),
                            Char('>'),
                            Char('?'),
                        ],
                        vec![Empty, Transparent, Empty, Empty, Char('E'), Empty],
                    ]
                    .into(),
                ),
            ]),
            combos: Default::default(),
            magic: Default::default(),
            adaptive: Default::default(),
            dead: Default::default(),
            hold: Default::default(),
            fingering: {
                vec![
                    vec![LP, LR, LM, LI, LI, RI, RI, RM, RR, RP],
                    vec![LP, LR, LM, LI, LI, RI, RI, RM, RR, RP],
                    vec![LP, LR, LM, LI, LI, RI, RI, RM, RR, RP],
                    vec![LT, LT, LT, RT, RT, RT],
                ]
                .into()
            },
            fingering_name: Some(NamedFingering::Traditional),
            has_generated_shift: true,
        };

        assert_eq!(d, Dof(d_manual));

        let reconvert_json =
            serde_json::to_string_pretty(&d).expect("Couldn't reconvert to json value");

        println!("{reconvert_json}")
    }

    #[test]
    fn maximal_succesful() {
        let maximal_json = include_str!("../example_dofs/maximal.dof");

        serde_json::from_str::<DofInternal>(maximal_json).expect("Couldn't parse or validate Dof");
    }

    #[test]
    fn deserialize_minimal() {
        let minimal_test = DofIntermediate {
            name: "Qwerty".into(),
            authors: None,
            board: ParseKeyboard::Named(FormFactor::Ansi),
            year: None,
            description: None,
            languages: None,
            link: None,
            anchor: None,
            layers: BTreeMap::new(),
            fingering: Some(ParsedFingering::Implicit(NamedFingering::Angle)),
            combos: None,
            magic: None,
            adaptive: None,
            dead: None,
            hold: None,
        };

        let s = serde_json::to_string_pretty(&minimal_test).unwrap();

        println!("{s}")
    }

    #[test]
    fn buggy() {
        let buggy_json = include_str!("../example_dofs/buggy.dof");

        let buggy = serde_json::from_str::<Dof>(buggy_json).expect("couldn't parse buggy json");

        assert_eq!(buggy.layers().len(), 4);
        assert_eq!(buggy.anchor(), Anchor(0, 0));
    }

    fn rk(width: f64) -> RelativeKey {
        RelativeKey {
            width,
            has_key: true,
        }
    }

    #[test]
    fn parse_maximal() {
        use Finger::*;
        use Key::*;
        use SpecialKey::*;
        use combos::ck;

        let maximal_json = include_str!("../example_dofs/maximal.dof");

        let maximal_test = DofIntermediate {
            name: "Qwerty".into(),
            authors: Some(vec!["Christopher Latham Sholes".into()]),
            year: Some(1878),
            description: Some("the OG. Without Qwerty, none of this would be necessary.".into()),
            languages: Some(BTreeMap::from_iter([("english".to_owned(), 100)])),
            link: Some("https://en.wikipedia.org/wiki/QWERTY".into()),
            anchor: Some(Anchor::new(0, 0)),
            layers: BTreeMap::from_iter([
                (
                    "main".into(),
                    crate::Layer::from(vec![
                        vec![
                            Char('`'),
                            Char('1'),
                            Char('2'),
                            Char('3'),
                            Char('4'),
                            Char('5'),
                            Char('6'),
                            Char('7'),
                            Char('8'),
                            Char('9'),
                            Char('0'),
                            Char('-'),
                            Char('='),
                            Special(Backspace),
                        ],
                        vec![
                            Special(Tab),
                            Char('q'),
                            Char('w'),
                            Char('e'),
                            Char('r'),
                            Char('t'),
                            Char('y'),
                            Char('u'),
                            Char('i'),
                            Char('o'),
                            Char('p'),
                            Char('['),
                            Char(']'),
                            Char('\\'),
                        ],
                        vec![
                            Special(Caps),
                            Char('a'),
                            Char('s'),
                            Char('d'),
                            Char('f'),
                            Char('g'),
                            Char('h'),
                            Char('j'),
                            Char('k'),
                            Char('l'),
                            Char(';'),
                            Char('\''),
                            Special(Enter),
                        ],
                        vec![
                            Special(Shift),
                            Char('z'),
                            Char('x'),
                            Char('c'),
                            Char('v'),
                            Char('b'),
                            Char('n'),
                            Char('m'),
                            Char(','),
                            Char('.'),
                            Char('/'),
                            Special(Shift),
                        ],
                        vec![
                            Empty,
                            Magic {
                                label: "acc".into(),
                            },
                            Magic {
                                label: "mgc".into(),
                            },
                            Special(Space),
                            Layer {
                                label: "altgr".into(),
                            },
                            Empty,
                            Empty,
                            Char('ß'),
                        ],
                    ]),
                ),
                (
                    "shift".into(),
                    crate::Layer::from(vec![
                        vec![
                            Char('~'),
                            Char('!'),
                            Char('@'),
                            Char('#'),
                            Char('$'),
                            Char('%'),
                            Char('^'),
                            Char('&'),
                            Char('*'),
                            Char('('),
                            Char(')'),
                            Char('_'),
                            Char('+'),
                            Special(Backspace),
                        ],
                        vec![
                            Special(Tab),
                            Char('Q'),
                            Char('W'),
                            Char('E'),
                            Char('R'),
                            Char('T'),
                            Char('Y'),
                            Char('U'),
                            Char('I'),
                            Char('O'),
                            Char('P'),
                            Char('{'),
                            Char('}'),
                            Char('|'),
                        ],
                        vec![
                            Special(Caps),
                            Char('A'),
                            Char('S'),
                            Char('D'),
                            Char('F'),
                            Char('G'),
                            Char('H'),
                            Char('J'),
                            Char('K'),
                            Char('L'),
                            Char(':'),
                            Char('\"'),
                            Special(Enter),
                        ],
                        vec![
                            Special(Shift),
                            Char('Z'),
                            Char('X'),
                            Char('C'),
                            Char('V'),
                            Char('B'),
                            Char('N'),
                            Char('M'),
                            Char('<'),
                            Char('>'),
                            Char('?'),
                            Special(Shift),
                        ],
                        vec![
                            Empty,
                            Empty,
                            Magic {
                                label: "mgc".into(),
                            },
                            Special(Space),
                            Word("altgr".into()),
                            Empty,
                            Empty,
                            Word("SS".into()),
                        ],
                    ]),
                ),
                (
                    "altgr".into(),
                    crate::Layer::from(vec![
                        vec![
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Special(Backspace),
                        ],
                        vec![
                            Special(Tab),
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Word("tb".into()),
                            Transparent,
                            Char('ü'),
                            Transparent,
                            Char('ö'),
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                        ],
                        vec![
                            Special(Caps),
                            Char('ä'),
                            Transparent,
                            Transparent,
                            Transparent,
                            Magic {
                                label: "mgc2".into(),
                            },
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Special(Enter),
                        ],
                        vec![
                            Special(Shift),
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Transparent,
                            Special(Shift),
                        ],
                        vec![
                            Empty,
                            Empty,
                            Magic {
                                label: "mgc".into(),
                            },
                            Special(Space),
                            Transparent,
                            Empty,
                            Empty,
                            Empty,
                        ],
                    ]),
                ),
            ]),
            fingering: {
                Some(ParsedFingering::Explicit(Fingering::from(vec![
                    vec![LP, LP, LR, LM, LI, LI, RI, RI, RM, RR, RP, RP, RP, RP],
                    vec![LP, LP, LR, LM, LI, LI, RI, RI, RM, RR, RP, RP, RP, RP],
                    vec![LP, LP, LR, LM, LI, LI, RI, RI, RM, RR, RP, RP, RP],
                    vec![LP, LR, LM, LI, LI, LI, RI, RI, RM, RR, RP, RP],
                    vec![LP, LP, LT, LT, LT, RT, RT, RP],
                ])))
            },
            board: ParseKeyboard::Relative(RelativeKeyboard::from(vec![
                vec![
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(2.0),
                ],
                vec![
                    rk(1.5),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.5),
                ],
                vec![
                    rk(1.75),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(2.25),
                ],
                vec![
                    rk(2.25),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(1.0),
                    rk(2.75),
                ],
                vec![
                    rk(1.25),
                    rk(1.25),
                    rk(1.25),
                    rk(6.25),
                    rk(1.25),
                    rk(1.25),
                    rk(1.25),
                    rk(1.25),
                ],
            ])),
            hold: None,
            combos: Some(ParseCombos(BTreeMap::from([
                (
                    "main".to_string(),
                    BTreeMap::from([
                        (vec![ck(Char('d'), 0), ck(Char('f'), 0)], Char('x')),
                        (vec![ck(Char('j'), 0), ck(Char('k'), 0)], Char('6')),
                    ]),
                ),
                (
                    "shift".to_string(),
                    BTreeMap::from([(vec![ck(Special(Shift), 1), ck(Char('?'), 0)], Char('X'))]),
                ),
            ]))),
            magic: Some(crate::magic::Magic {
                keys: BTreeMap::from([
                    (
                        "mgc".into(),
                        MagicKey {
                            label: "mgc".into(),
                            rules: BTreeMap::from([
                                ("a".into(), "b".into()),
                                ("abc".into(), "defghijklmnopqrstuvwxyz".into()),
                            ]),
                            max_leading_length: 3,
                            max_output_length: 23,
                        },
                    ),
                    (
                        "mgc2".into(),
                        MagicKey {
                            label: "mgc2".into(),
                            rules: BTreeMap::from([("more".into(), " magic".into())]),
                            max_leading_length: 4,
                            max_output_length: 6,
                        },
                    ),
                ]),
            }),
            adaptive: {
                let mut adaptive = Adaptive::default();
                adaptive
                    .add_rule("u", vec![vec![Char('e'), Char('o')]])
                    .unwrap();
                adaptive
                    .add_rule(
                        "abc",
                        vec![
                            vec![Char('x'), Char('y'), Char('z')],
                            vec![Char(','), Char('.')],
                        ],
                    )
                    .unwrap();
                Some(adaptive)
            },
            dead: {
                let mut acc = DeadKey::new("acc");
                acc.add_rule(Char('e'), Char('è')).unwrap();
                acc.add_rule(Char('a'), Char('à')).unwrap();
                acc.add_rule(Char('r'), Char('é')).unwrap();
                acc.add_rule(Char('n'), "&grave".into()).unwrap();
                acc.add_rule(Special(Space), Char('`')).unwrap();
                let mut grave = DeadKey::new("grave");
                grave.add_rule(Char('e'), Char('ê')).unwrap();
                grave.add_rule(Char('w'), Word("word".into())).unwrap();
                Some(Dead::new(&[acc, grave]))
            },
        };

        let dof_maximal = serde_json::from_str::<DofIntermediate>(maximal_json)
            .expect("couldn't parse explicit json");

        assert_eq!(dof_maximal, maximal_test);
    }

    #[test]
    fn adaptive_round_trip() {
        let maximal_json = include_str!("../example_dofs/maximal.dof");

        let maximal = serde_json::from_str::<Dof>(maximal_json).expect("couldn't parse dof");
        let reconvert_json = serde_json::to_string(&maximal).unwrap();

        assert!(reconvert_json.contains(r#""adaptive":{"abc":["x y z",", ."],"u":["e o"]}"#));
        assert_eq!(
            serde_json::from_str::<Dof>(&reconvert_json)
                .unwrap()
                .adaptive(),
            maximal.adaptive()
        );
    }

    #[test]
    fn no_adaptive_field_without_swaps() {
        let minimal_json = include_str!("../example_dofs/minimal_valid.dof");

        let mut inter = serde_json::from_str::<DofIntermediate>(minimal_json).unwrap();
        assert!(!serde_json::to_string(&inter).unwrap().contains("adaptive"));

        inter.adaptive = Some(Adaptive::default());
        let dof = Dof::from(DofInternal::try_from(inter).unwrap());
        assert!(!serde_json::to_string(&dof).unwrap().contains("adaptive"));
    }

    #[test]
    fn adaptive_keys_on_main_layer() {
        let minimal_json = include_str!("../example_dofs/minimal_valid.dof");

        let mut inter = serde_json::from_str::<DofIntermediate>(minimal_json).unwrap();
        let mut adaptive = Adaptive::default();
        adaptive
            .add_rule("u", vec![vec![Key::Char('e'), Key::Char('E')]])
            .unwrap();
        inter.adaptive = Some(adaptive);

        assert_eq!(
            DofInternal::try_from(inter.clone()),
            Err(DErr::AdaptiveKeyNotFound("u".into(), "E".into()).into())
        );

        let main = inter.layers.get_mut("main").unwrap();
        main.set_key(Pos::new(0, 0), Key::Char('E')).unwrap();
        main.set_key(Pos::new(0, 1), Key::Char('E')).unwrap();

        assert_eq!(
            DofInternal::try_from(inter),
            Err(DErr::AmbiguousAdaptiveKey("u".into(), "E".into()).into())
        );
    }

    fn minimal_with_dead(rules: &[(&str, &str, &str)]) -> DofIntermediate {
        let minimal_json = include_str!("../example_dofs/minimal_valid.dof");

        let mut keys = BTreeMap::new();
        for &(label, trigger, output) in rules {
            keys.entry(label)
                .or_insert_with(|| DeadKey::new(label))
                .add_rule(trigger.into(), output.into())
                .unwrap();
        }

        let mut inter = serde_json::from_str::<DofIntermediate>(minimal_json).unwrap();
        inter.dead = Some(Dead::new(&keys.into_values().collect::<Vec<_>>()));
        inter
    }

    #[test]
    fn dead_round_trip() {
        for json in [
            include_str!("../example_dofs/maximal.dof"),
            include_str!("../example_dofs/us_international.dof"),
        ] {
            let dof = serde_json::from_str::<Dof>(json).expect("couldn't parse dof");
            let reconvert_json = serde_json::to_string(&dof).unwrap();

            assert!(!dof.dead().is_empty());
            assert_eq!(
                serde_json::from_str::<Dof>(&reconvert_json).unwrap().dead(),
                dof.dead()
            );
        }
    }

    #[test]
    fn no_dead_field_without_rules() {
        let mut inter = minimal_with_dead(&[]);

        for dead in [
            None,
            Some(Dead::default()),
            Some(Dead::new(&[DeadKey::new("acc")])),
        ] {
            inter.dead = dead;
            let dof = Dof::from(DofInternal::try_from(inter.clone()).unwrap());
            assert!(!serde_json::to_string(&dof).unwrap().contains("dead"));
        }
    }

    #[test]
    fn invalid_dead_keys() {
        let convert = |rules| DofInternal::try_from(minimal_with_dead(rules)).map(|_| ());

        assert_eq!(
            convert(&[("acc", "é", "è")]),
            Err(DErr::DeadTriggerNotFound("acc".into(), "é".into()).into())
        );
        assert_eq!(convert(&[("acc", " ", "`")]), Ok(()));
        assert_eq!(
            convert(&[("acc", "n", "&grave")]),
            Err(DErr::UnknownDeadKey("acc".into(), "&grave".into()).into())
        );
        assert_eq!(
            convert(&[("acc", "n", "&acc")]),
            Err(DErr::DeadKeyCircle("acc".into()).into())
        );
        assert_eq!(
            convert(&[("a", "n", "&b"), ("b", "n", "&c"), ("c", "n", "&b")]),
            Err(DErr::DeadKeyCircle("b".into()).into())
        );
        assert_eq!(
            convert(&[
                ("a", "n", "&b"),
                ("a", "m", "&c"),
                ("b", "n", "&c"),
                ("c", "e", "è")
            ]),
            Ok(())
        );
    }

    #[test]
    fn label_in_magic_and_dead() {
        let mut inter = minimal_with_dead(&[("acc", "e", "è")]);
        inter.magic = Some(Magic::new(&[MagicKey::new("acc")]));

        assert_eq!(
            DofInternal::try_from(inter),
            Err(DErr::MagicAndDeadLabel("acc".into()).into())
        );
    }

    #[test]
    fn unknown_label_on_main_layer() {
        let mut inter = minimal_with_dead(&[("acc", "e", "è")]);
        let main = inter.layers.get_mut("main").unwrap();
        main.set_key(Pos::new(0, 0), "&unknown".into()).unwrap();

        assert!(DofInternal::try_from(inter).is_ok());
    }

    #[test]
    fn dead_trigger_on_main_layer_twice() {
        let mut inter = minimal_with_dead(&[("acc", "e", "è")]);
        let main = inter.layers.get_mut("main").unwrap();
        main.set_key(Pos::new(0, 0), Key::Char('e')).unwrap();

        assert!(DofInternal::try_from(inter).is_ok());
    }

    #[test]
    fn dead_sequences() {
        use Key::*;

        let maximal_json = include_str!("../example_dofs/maximal.dof");
        let maximal = serde_json::from_str::<Dof>(maximal_json).unwrap();

        assert_eq!(
            maximal.dead_sequences('ê'),
            [("acc", vec![Char('n'), Char('e')])]
        );
        assert_eq!(
            maximal.dead_sequences('Ê'),
            [("acc", vec![Char('n'), Char('E')])]
        );
        assert!(maximal.dead_sequences('e').is_empty());
    }

    #[test]
    fn dead_keys_follow_letters() {
        let maximal_json = include_str!("../example_dofs/maximal.dof");
        let maximal = serde_json::from_str::<Dof>(maximal_json).unwrap();

        let mut moved = maximal.clone();
        moved.swap(("main", (1, 3)), ("main", (2, 1))).unwrap();
        assert_eq!(
            moved.main_layer().get_key(Pos::new(2, 1)),
            Ok(&'e'.to_string().into())
        );

        let json = serde_json::to_string(&moved).unwrap();
        let moved = serde_json::from_str::<Dof>(&json).unwrap();

        assert_eq!(moved.dead(), maximal.dead());
        for c in ['è', 'à', 'ê', 'È'] {
            assert_eq!(moved.dead_sequences(c), maximal.dead_sequences(c));
        }
    }

    #[test]
    fn us_international() {
        use Key::*;

        let json = include_str!("../example_dofs/us_international.dof");
        let dof = serde_json::from_str::<Dof>(json).expect("couldn't parse us international");

        for (output, label, key) in [
            ('è', "grave", Char('e')),
            ('É', "acute", Char('E')),
            ('ç', "acute", Char('c')),
            ('ñ', "tilde", Char('n')),
            ('Ü', "diaeresis", Char('U')),
            ('\'', "acute", Special(SpecialKey::Space)),
            ('~', "tilde", Special(SpecialKey::Space)),
        ] {
            assert_eq!(
                dof.dead().key(label).unwrap().output(&key),
                Some(Char(output))
            );
            assert_eq!(dof.dead_sequences(output), [(label, vec![key])]);
        }
    }

    #[test]
    fn opal() {
        let opal_json = include_str!("../example_dofs/opal.dof");

        let opal = serde_json::from_str::<Dof>(opal_json).expect("couldn't parse opal json");

        let magic = opal.magic().key("mgc").unwrap();
        for c in opal.main_layer().keys().filter_map(Key::char_output) {
            assert!(
                magic.rule(&c.to_string()).is_some(),
                "no magic rule for {c}"
            );
        }

        let type_keys = |keys: &str| {
            keys.chars().fold(String::new(), |mut text, c| {
                text += &opal.adaptive().output(&text, &Key::Char(c)).to_string();
                text
            })
        };
        assert_eq!(type_keys("guost"), "guest");
        assert_eq!(type_keys("quete"), "quote");
    }

    fn with_hold(hold: &str) -> std::result::Result<Dof, String> {
        let json = format!(
            r#"{{
                "name": "Hold",
                "board": "ansi",
                "layers": {{ "main": ["a b c d !@nav"], "nav": ["1 * * * *"] }},
                "hold": {hold},
                "fingering": ["0 1 2 3 3"]
            }}"#
        );
        serde_json::from_str(&json).map_err(|e| e.to_string())
    }

    #[test]
    fn hold() {
        let dof = with_hold(r#"{ "main": ["sft ctl x ~ @nav"], "nav": ["~ * ~ esc *"] }"#).unwrap();
        let holds = |dof: &Dof, layer| {
            [0, 1, 2, 3, 4].map(|col| dof.hold(layer, (0, col)).map(Key::to_string))
        };
        let some = |key: &str| Some(key.to_string());

        let main = [some("sft"), some("ctl"), some("x"), None, some("@nav")];
        assert_eq!(holds(&dof, "main"), main);
        assert_eq!(holds(&dof, "shift"), main);
        assert_eq!(
            holds(&dof, "nav"),
            [None, some("ctl"), None, some("esc"), some("@nav")]
        );
        assert_eq!(dof.hold("main", (1, 0)), None);
        assert_eq!(dof.hold("other", (0, 0)), None);

        // Transparent keys do what the main layer does, and that includes their hold
        let dof = with_hold(r#"{ "main": ["sft ctl x ~ @nav"] }"#).unwrap();
        assert_eq!(
            holds(&dof, "nav"),
            [None, some("ctl"), some("x"), None, some("@nav")]
        );

        let dof = with_hold(r#"{ "nav": ["* * ~ esc *"] }"#).unwrap();
        assert_eq!(holds(&dof, "main"), [None, None, None, None, None]);
        assert_eq!(holds(&dof, "nav"), [None, None, None, some("esc"), None]);
    }

    fn assert_round_trip(json: &str) {
        let dof = serde_json::from_str::<Dof>(json).unwrap();
        let saved = serde_json::to_string(&dof).unwrap();
        assert_eq!(serde_json::from_str::<Dof>(&saved).unwrap(), dof, "{saved}");
    }

    #[test]
    fn examples_round_trip() {
        for json in [
            include_str!("../example_dofs/aptmak.dof"),
            include_str!("../example_dofs/buggy.dof"),
            include_str!("../example_dofs/home_row_mods.dof"),
            include_str!("../example_dofs/maximal.dof"),
            include_str!("../example_dofs/minimal_valid.dof"),
            include_str!("../example_dofs/opal.dof"),
            include_str!("../example_dofs/us_international.dof"),
        ] {
            assert_round_trip(json);
        }
    }

    #[test]
    fn anchor_round_trip() {
        for (board, anchor) in [
            (r#""ansi""#, "[0, 0]"),
            (r#""ansi""#, "[1, 1]"),
            (r#""ansi""#, "[2, 1]"),
            (r#""ortho""#, "[1, 0]"),
            (r#"["k k k", "k k k"]"#, "[0, 0]"),
            (r#"["k k k", "k k k"]"#, "[1, 1]"),
            (r#"[["0 0.5"], ["0 1.5", "1 1.5", "2 1.5"]]"#, "[1, 1]"),
        ] {
            assert_round_trip(&format!(
                r#"{{
                    "name": "Anchor",
                    "board": {board},
                    "anchor": {anchor},
                    "layers": {{ "main": ["a b"] }},
                    "fingering": ["0 1"]
                }}"#
            ));
        }
    }

    #[test]
    fn layouts_with_too_many_rows() {
        let load = |board: &str, fingering: &str| {
            let json = format!(
                r#"{{
                    "name": "Rows",
                    "board": {board},
                    "layers": {{ "main": ["a b", "c d", "e f", "g h", "i j"] }},
                    "fingering": {fingering}
                }}"#
            );
            serde_json::from_str::<Dof>(&json).map_err(|e| e.to_string())
        };
        let error = Err(DErr::LayoutDoesntFit.to_string());
        let explicit = r#"["0 1", "0 1", "0 1", "0 1", "0 1"]"#;

        assert_eq!(load(r#""ansi""#, r#""angle""#), error);
        assert_eq!(load(r#""ortho""#, r#""traditional""#), error);
        assert_eq!(load(r#""ortho""#, explicit), error);
        assert_eq!(load(r#"["k k", "k k", "k k", "k k"]"#, explicit), error);

        let dof = load(r#"["k k", "k k", "k k", "k k", "k k"]"#, explicit).unwrap();
        assert_eq!(dof.keys().len(), 20);
    }

    #[test]
    fn combos_round_trip() {
        for (layer, combo) in [
            ("main", "a x"),
            ("main", "e e-2"),
            ("main", "e-2 e-3"),
            ("main", "x-2-1 x-2"),
            ("shift", "A E-3"),
        ] {
            assert_round_trip(&format!(
                r#"{{
                    "name": "Combos",
                    "board": "ansi",
                    "layers": {{ "main": ["a e", "x x-2 e x", "e"] }},
                    "combos": {{ "{layer}": {{ "{combo}": "y" }} }}
                }}"#
            ));
        }
    }

    #[test]
    fn hold_round_trip() {
        for hold in [
            r#"{ "main": ["sft ctl x ~ @nav"], "nav": ["~ * ~ esc *"] }"#,
            "{}",
        ] {
            let dof = with_hold(hold).unwrap();
            let json = serde_json::to_string(&dof).unwrap();
            assert_eq!(serde_json::from_str::<Dof>(&json).unwrap(), dof);
            assert_eq!(json.contains("hold"), hold != "{}");
        }
    }

    #[test]
    fn invalid_hold() {
        for (hold, error) in [
            (r#"{ "shift": ["~ ~ ~ ~ ~"] }"#, DErr::HoldOnShiftLayer),
            (
                r#"{ "sym": ["~ ~ ~ ~ ~"] }"#,
                DErr::UnknownHoldLayer("sym".into()),
            ),
            (
                r#"{ "main": ["~ ~ ~ ~"] }"#,
                DErr::IncompatibleHoldShape("main".into()),
            ),
            (
                r#"{ "main": ["~ ~ ~ ~ @sym"] }"#,
                DErr::LayersNotFound(vec!["sym".into()]),
            ),
        ] {
            assert_eq!(with_hold(hold).unwrap_err(), error.to_string());
        }
        for key in ["*", "word", "rpt", "&mgc", "!sft"] {
            let hold = format!(r#"{{ "main": ["~ {key} ~ ~ ~"] }}"#);
            let error = DErr::InvalidHold("main".into(), key.into());
            assert_eq!(with_hold(&hold).unwrap_err(), error.to_string());
        }
    }

    #[test]
    fn one_shot_layers_exist() {
        let json = r#"{
            "name": "One-shot",
            "board": "ansi",
            "layers": { "main": ["a !@nav"], "nav": ["1 !@sym"] },
            "fingering": ["0 1"]
        }"#;
        assert_eq!(
            serde_json::from_str::<Dof>(json).unwrap_err().to_string(),
            DErr::LayersNotFound(vec!["sym".into()]).to_string()
        );
    }

    #[test]
    fn errors_say_what_is_wrong() {
        let error = |board: &str, fingering: &str| {
            let json = format!(
                r#"{{
                    "name": "Error",
                    "board": {board},
                    "layers": {{ "main": ["a"] }}
                    {fingering}
                }}"#
            );
            serde_json::from_str::<Dof>(&json).unwrap_err().to_string()
        };

        let moonlander = DErr::UnknownKeyboardType(FormFactor::Custom("moonlander".into()));
        assert_eq!(error(r#""moonlander""#, ""), moonlander.to_string());
        for board in [r#"["k x"]"#, r#"[["1"]]"#] {
            assert!(error(board, "").contains("expected the name of a board"));
        }
        let finger = error(r#""ansi""#, r#", "fingering": ["LQ"]"#);
        assert!(finger.contains("a finger like"), "{finger}");
    }

    #[test]
    fn shift_as_a_layer_key() {
        for keys in ["a @shift", "a !@shift"] {
            assert_round_trip(&format!(
                r#"{{ "name": "Shift", "board": "ansi", "layers": {{ "main": ["{keys}"] }} }}"#
            ));
        }
        assert!(with_hold(r#"{ "main": ["~ @shift ~ ~ ~"] }"#).is_ok());
    }

    #[test]
    fn home_row_mods() {
        let json = include_str!("../example_dofs/home_row_mods.dof");
        let dof = serde_json::from_str::<Dof>(json).expect("couldn't parse home row mods");

        assert_eq!(dof.hold("main", (1, 3)), Some(&"sft".into()));
        assert_eq!(dof.hold("main", (3, 2)), Some(&"@num".into()));
        assert!(dof.main_layer().keys().any(Key::is_one_shot));
    }

    #[test]
    fn lang_fn() {
        let languages = &[Language::new("English", 100)];

        let languages = match languages {
            [lang] if lang == &Language::default() => None,
            _ => Some(languages),
        };

        println!("{:?}", languages)
    }
}
