#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

mod board;
mod kanata;
mod mana2;
mod zmk;

use std::str::FromStr;

use libdof::{Dof, DofError};
use thiserror::Error;

/// A format that a [`Dof`] can be converted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// The `.jsonc` files of mana2, which akl.gg can import too.
    Mana2,
    /// A `.kbd` config for kanata.
    Kanata,
    /// A `.keymap` for ZMK with the module zmk-adaptive-key.
    Zmk,
}

/// What a format needs to know besides the layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Options {
    /// The contents of a devicetree file with a `zmk,physical-layout`, which says where the keys of the
    /// keyboard are. Only for [`Format::Zmk`]. Without it, the keys are in the order of the layout.
    pub board: Option<String>,
}

impl Format {
    /// All formats.
    pub const ALL: [Self; 3] = [Self::Mana2, Self::Kanata, Self::Zmk];

    /// The name of the format, which is also how it's parsed.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mana2 => "mana2",
            Self::Kanata => "kanata",
            Self::Zmk => "zmk",
        }
    }

    /// The file extension that the format uses.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Mana2 => "jsonc",
            Self::Kanata => "kbd",
            Self::Zmk => "keymap",
        }
    }
}

impl FromStr for Format {
    type Err = ExportError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_lowercase().as_str() {
            "mana2" | "akl" | "akl.gg" => Ok(Self::Mana2),
            "kanata" => Ok(Self::Kanata),
            "zmk" => Ok(Self::Zmk),
            _ => Err(ExportError::UnknownFormat(s.into())),
        }
    }
}

/// A converted layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// The contents of the file.
    pub text: String,
    /// Descriptions of what's on the layout but not in the file.
    pub lost: Vec<String>,
}

/// A layout that was read from another format.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// The layout. Its name is empty, because the name of a layout is not in the file.
    pub dof: Dof,
    /// Descriptions of what's in the file but not on the layout.
    pub lost: Vec<String>,
}

/// Reasons a file can't be read.
#[derive(Debug, Error)]
#[allow(missing_docs)]
pub enum ImportError {
    #[error("{0} files can't be read yet, only written")]
    NotReadable(&'static str),
    #[error("this is not a layout for mana2 or akl.gg: {0}")]
    InvalidJson(#[from] serde_json::Error),
    #[error(
        "can't read the key '{key}' in {place}, it has to be one character, space, skip or repeat"
    )]
    InvalidKey { place: String, key: String },
    #[error("can't read the key '{group}' in {place}, it has to look like (tap hold)")]
    InvalidGroup { place: String, group: String },
    #[error(
        "'{finger}' in {place} of the fingermap is not a finger, expected a number from 0 to 9"
    )]
    InvalidFinger { place: String, finger: String },
    #[error("{place} has {keys} keys, but {fingers} fingers in the fingermap")]
    NotEnoughFingers {
        place: String,
        keys: usize,
        fingers: usize,
    },
    #[error(
        "rowOrColumnStagger needs a number for every {line} of the layout, but there are only {offsets}"
    )]
    NotEnoughStagger { line: &'static str, offsets: usize },
    #[error("the layout has no keys that type a character")]
    NoKeys,
    #[error(transparent)]
    InvalidDof(#[from] DofError),
}

/// Reasons a layout can't be converted.
#[derive(Debug, Error)]
#[allow(missing_docs)]
pub enum ExportError {
    #[error("unknown format '{0}', expected mana2, akl, kanata or zmk")]
    UnknownFormat(String),
    #[error("the layout has no keys that type a character")]
    NoKeys,
    #[error("there are too many magic, repeat and duplicate keys to give each one its own symbol")]
    NoSymbolLeft,
    #[error("kanata doesn't accept the generated config: {0}")]
    InvalidKanata(String),
    #[error("can't use this board: {0}")]
    InvalidBoard(String),
}

/// Read a layout from the text of a file in another format.
pub fn import(text: &str, format: Format) -> Result<Import, ImportError> {
    match format {
        Format::Mana2 => mana2::import(text),
        Format::Kanata | Format::Zmk => Err(ImportError::NotReadable(format.name())),
    }
}

/// Convert a layout to another format.
pub fn export(dof: &Dof, format: Format, options: &Options) -> Result<Export, ExportError> {
    match format {
        Format::Mana2 => mana2::export(dof),
        Format::Kanata => kanata::export(dof),
        Format::Zmk => zmk::export(dof, options),
    }
}
