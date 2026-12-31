#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

mod board;
mod kanata;
mod mana2;
mod zmk;

use std::str::FromStr;

use libdof::Dof;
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

/// Convert a layout to another format.
pub fn export(dof: &Dof, format: Format, options: &Options) -> Result<Export, ExportError> {
    match format {
        Format::Mana2 => mana2::export(dof),
        Format::Kanata => kanata::export(dof),
        Format::Zmk => zmk::export(dof, options),
    }
}
