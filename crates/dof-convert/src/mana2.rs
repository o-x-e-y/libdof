//! The structs match the ones in mana2's core/load_layout.go.

mod import;

use std::collections::BTreeMap;

use libdof::{
    Dof, Keyboard,
    dofinitions::{Finger, Key, SpecialKey},
    keyboard::PhysicalKey,
};
use serde::{Deserialize, Deserializer, Serialize};

pub use import::import;

use crate::{Export, ExportError};

/// Characters to use for keys that don't have one of their own.
const SYMBOLS: [char; 12] = ['*', '@', '#', '$', '★', '☆', '✦', '✧', '◆', '◇', '●', '○'];

#[derive(Serialize, Deserialize)]
struct LayoutFile {
    layout: Keys,
    #[serde(default, deserialize_with = "or_default")]
    fingermap: Vec<String>,
    #[serde(default, deserialize_with = "or_default")]
    board: Board,
    #[serde(default, deserialize_with = "or_default")]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    combos: Vec<Combo>,
    #[serde(default, deserialize_with = "or_default", skip_serializing)]
    layers: Vec<Layer>,
    #[serde(default, deserialize_with = "or_default")]
    magic: Magic,
}

#[derive(Serialize, Deserialize)]
struct Keys {
    #[serde(default, deserialize_with = "or_default")]
    fingers: Vec<String>,
    #[serde(default, deserialize_with = "or_default")]
    thumbs: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Board {
    #[serde(deserialize_with = "or_default")]
    is_row_staggered: bool,
    #[serde(deserialize_with = "or_default", skip_serializing)]
    mirror_left_row_stagger: bool,
    #[serde(deserialize_with = "or_default", skip_serializing)]
    split_angle: f64,
    #[serde(deserialize_with = "or_default")]
    row_or_column_stagger: Vec<f64>,
}

#[derive(Serialize, Deserialize)]
struct Combo {
    #[serde(default, deserialize_with = "or_default")]
    inputs: Inputs,
    #[serde(default, deserialize_with = "or_default")]
    output: String,
}

#[derive(Deserialize)]
struct Layer {
    #[serde(default, deserialize_with = "or_default")]
    name: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Magic {
    #[serde(default, deserialize_with = "or_default")]
    rules: Vec<Rule>,
}

#[derive(Serialize, Deserialize)]
struct Rule {
    #[serde(default, deserialize_with = "or_default")]
    inputs: Inputs,
    #[serde(default, deserialize_with = "or_default")]
    output: String,
}

/// mana2 has a text for rules and a list for combos, but akl.gg and older files have both for both.
#[derive(Serialize, Deserialize)]
#[serde(untagged, expecting = "expected a string or a list of strings")]
enum Inputs {
    One(String),
    Many(Vec<String>),
}

impl Default for Inputs {
    fn default() -> Self {
        Self::Many(Vec::new())
    }
}

impl Inputs {
    fn as_slice(&self) -> &[String] {
        match self {
            Self::One(input) => std::slice::from_ref(input),
            Self::Many(inputs) => inputs,
        }
    }
}

/// Go reads `null` as an empty value, and mana2 writes it for empty lists.
fn or_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

impl Rule {
    fn new(lead: &str, key: char, output: &str) -> Self {
        Self {
            inputs: Inputs::One(format!("{lead}{key}")),
            output: format!("{lead}{output}"),
        }
    }
}

struct Cell<'a> {
    text: String,
    finger: Finger,
    key: &'a PhysicalKey,
}

const SKIP: &str = "skip";

pub fn export(dof: &Dof) -> Result<Export, ExportError> {
    let main = dof.main_layer();
    let mut chars = main
        .keys()
        .zip(dof.fingering().keys())
        .filter_map(|(key, finger)| key.char_output().map(|c| (c, *finger)))
        .collect::<Vec<_>>();

    let mut holds = BTreeMap::new();
    let mut lost_holds = Vec::new();
    for key in dof.keys().iter().filter(|key| key.is_on_layer("main")) {
        // mana2 only has holds for keys that are written as one character
        let magic = |label| dof.magic().key(label).is_some();
        let has_character = match key.output() {
            Key::Char(_) | Key::Special(SpecialKey::Repeat) => true,
            key => key.magic_label().is_some_and(magic),
        };

        match dof.hold("main", key.pos()) {
            Some(&Key::Char(c)) if has_character && chars.iter().all(|(other, _)| *other != c) => {
                chars.push((c, key.finger()));
                holds.insert((key.row(), key.col()), c);
            }
            Some(hold) => lost_holds.push(hold.to_string()),
            None => {}
        }
    }
    let mut symbols = SYMBOLS
        .into_iter()
        .filter(|s| chars.iter().all(|(c, _)| c != s));
    let mut symbol = || symbols.next().ok_or(ExportError::NoSymbolLeft);

    let mut lost = Vec::new();
    let mut left_out = Vec::new();
    let mut rules = Vec::new();
    let mut seen = Vec::<(char, Finger)>::new();
    let mut has_space = false;
    let mut thumbs = [vec![], vec![]];
    let mut rows = Vec::new();

    let fingers = dof.fingering().rows();
    for (y, ((keys, fingers), board)) in
        main.rows().zip(fingers).zip(dof.board().rows()).enumerate()
    {
        let mut row = Vec::new();

        for (x, ((key, &finger), physical)) in keys.iter().zip(fingers).zip(board).enumerate() {
            let magic = key.magic_label().and_then(|label| dof.magic().key(label));

            let text = match key {
                Key::Empty | Key::Transparent => SKIP.to_string(),
                Key::Special(SpecialKey::Space) if has_space => {
                    lost.push(
                        "another space key, because mana2 doesn't have duplicate keys".into(),
                    );
                    SKIP.to_string()
                }
                Key::Special(SpecialKey::Space) => {
                    has_space = true;
                    "space".to_string()
                }
                Key::Special(SpecialKey::Repeat) => {
                    let s = symbol()?;
                    rules.extend(chars.iter().map(|(c, _)| {
                        let c = c.to_string();
                        Rule::new(&c, s, &c)
                    }));
                    s.to_string()
                }
                Key::Char(c) => match seen.iter().find(|(other, _)| other == c) {
                    None => {
                        seen.push((*c, finger));
                        c.to_string()
                    }
                    // mana2 doesn't allow duplicate keys. With a key on each hand, the second one is
                    // for after a character on the other hand.
                    Some((_, first)) => {
                        let s = symbol()?;
                        let both_hands = first.hand() != finger.hand();
                        let leads = chars.iter().filter(|(lead, lead_finger)| {
                            lead != c && (!both_hands || lead_finger.hand() != finger.hand())
                        });
                        rules.extend(
                            leads.map(|(lead, _)| Rule::new(&lead.to_string(), s, &c.to_string())),
                        );
                        lost.push(format!(
                            "the second {c} key is a magic key, written as {s}, because mana2 doesn't have duplicate keys"
                        ));
                        s.to_string()
                    }
                },
                _ if let Some(magic) = magic => {
                    let s = symbol()?;
                    for (lead, output) in magic.rules() {
                        if lead.chars().count() > 1 || output.chars().count() > 1 {
                            lost.push(format!(
                                "the magic rule {lead} -> {output} is in the file, but rules of more than one character may be ignored"
                            ));
                        }
                        rules.push(Rule::new(lead, s, output));
                    }
                    s.to_string()
                }
                key => {
                    left_out.push(key.to_string());
                    SKIP.to_string()
                }
            };

            let text = match holds.get(&(y, x)) {
                Some(hold) => format!("({text} {hold})"),
                None => text,
            };

            let is_thumb = finger.is_thumb();
            if is_thumb && text != SKIP {
                thumbs[usize::from(finger.is_on_right_hand())].push(text.clone());
            }
            row.push(Cell {
                text: if is_thumb { SKIP.into() } else { text },
                finger,
                key: physical,
            });
        }

        while row.last().is_some_and(|cell| cell.text == SKIP) {
            row.pop();
        }
        if !row.is_empty() {
            rows.push(row);
        }
    }

    if rows.is_empty() {
        return Err(ExportError::NoKeys);
    }
    if !left_out.is_empty() {
        left_out.sort();
        left_out.dedup();
        lost.push(format!("these keys: {}", left_out.join(" ")));
    }
    if !lost_holds.is_empty() {
        lost_holds.sort();
        lost_holds.dedup();
        lost.push(format!(
            "what keys do while they're held: {}",
            lost_holds.join(" ")
        ));
    }
    if !holds.is_empty() {
        lost.push(
            "on akl.gg, keys with a character on a hold, because it leaves out the whole key"
                .into(),
        );
    }
    if rows.len() > 4 {
        lost.push("akl.gg can't open this file, because it has more than 4 rows".into());
    }
    if !has_space {
        thumbs[1].push("space".into());
    }

    for lead in dof.adaptive().leading() {
        for key in main.keys() {
            let output = dof.adaptive().output(lead, key);
            if let (Key::Char(c), Key::Char(o)) = (key, output)
                && c != o
            {
                rules.push(Rule::new(lead, *c, &o.to_string()));
            }
        }

        // In a .dof only the longest lead applies, but here that's separate for each key. A rule that
        // types the key itself would turn it off, but akl.gg makes a magic key of a key with that.
        let shorter = &lead[lead.chars().next().map_or(0, char::len_utf8)..];
        let on = main.keys().filter_map(|key| {
            let is_swapped = |lead| dof.adaptive().output(lead, key) != key;
            (is_swapped(shorter) && !is_swapped(lead)).then(|| key.to_string())
        });
        let on = on.collect::<Vec<_>>().join(" ");
        if !on.is_empty() {
            lost.push(format!(
                "that {lead} turns off the swaps after {shorter} for these keys: {on}"
            ));
        }
    }

    let mut combos = Vec::new();
    for (layer, layer_combos) in &dof.combos().0 {
        for (positions, output) in layer_combos {
            let inputs = positions
                .iter()
                .map(|pos| main.get_key(*pos).ok()?.char_output())
                .collect::<Option<String>>();

            match (inputs, output) {
                (Some(inputs), Key::Char(c)) if layer == "main" => combos.push(Combo {
                    inputs: Inputs::Many(vec![inputs]),
                    output: c.to_string(),
                }),
                _ => lost.push(format!("the combo for {output} on the {layer} layer")),
            }
        }
    }

    for layer in dof.layers().keys() {
        if layer != "main" && layer != "shift" {
            lost.push(format!("the {layer} layer"));
        }
    }

    let join = |row: &[Cell], text: fn(&Cell) -> String| {
        row.iter().map(text).collect::<Vec<_>>().join(" ")
    };
    let file = LayoutFile {
        layout: Keys {
            fingers: rows.iter().map(|r| join(r, |c| c.text.clone())).collect(),
            thumbs: thumbs.map(|keys| keys.join(" ")).into(),
        },
        fingermap: rows
            .iter()
            .map(|r| join(r, |c| (c.finger as u8).to_string()))
            .collect(),
        board: board(&rows, &mut lost),
        combos,
        layers: Vec::new(),
        magic: Magic { rules },
    };

    let json = serde_json::to_string_pretty(&file).expect("the keys are all strings");
    let name = dof.name().replace(['\n', '\r'], " ");

    Ok(Export {
        text: format!("// {name}\n{json}\n"),
        lost,
    })
}

/// mana2 has either an offset for every row or one for every column.
fn board(rows: &[Vec<Cell>], lost: &mut Vec<String>) -> Board {
    let same = |a: f64, b: f64| (a - b).abs() < 0.001;
    let round = |offset: f64| (offset * 1000.0).round() / 1000.0;

    let is_row_staggered = rows
        .iter()
        .all(|row| row.iter().all(|cell| same(cell.key.y(), row[0].key.y())));

    let row_or_column_stagger = if is_row_staggered {
        let has_gaps = rows.iter().any(|row| {
            let mut keys = row.iter().enumerate();
            keys.any(|(i, cell)| !same(cell.key.x(), row[0].key.x() + i as f64))
        });
        if has_gaps {
            lost.push("gaps and wide keys within a row".into());
        }

        let first = rows[0][0].key.x();
        rows.iter().map(|r| round(r[0].key.x() - first)).collect()
    } else {
        lost.push(
            "the exact position of each key, there is only one vertical offset per column".into(),
        );

        // mana2 checks that there are more offsets than rows
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        (0..columns.max(rows.len() + 1))
            .map(|column| {
                let mut keys = rows.iter().enumerate();
                keys.find_map(|(y, row)| Some(row.get(column)?.key.y() - y as f64))
                    .map_or(0.0, round)
            })
            .collect()
    };

    Board {
        is_row_staggered,
        row_or_column_stagger,
        ..Board::default()
    }
}
