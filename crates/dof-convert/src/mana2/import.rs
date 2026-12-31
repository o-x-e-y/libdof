use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use libdof::{
    Dof, DofIntermediate, DofInternal, Keyboard, ParsedFingering,
    adaptive::Adaptive,
    combos::Combos,
    dofinitions::{Finger, FormFactor, Key, SpecialKey},
    interaction::Pos,
    keyboard::{ParseKeyboard, PhysicalKey, PhysicalKeyboard},
    magic::{Magic, MagicKey},
};

use super::{Board, Combo, LayoutFile, Rule, SYMBOLS};
use crate::{Import, ImportError};

/// Characters other than letters and digits that still are themselves if they have rules, instead of
/// the symbol for a magic key.
const PUNCTUATION: &str = " .,;:'\"/?!-()";

struct Cell {
    tap: Key,
    hold: Key,
    finger: Finger,
}

pub fn import(text: &str) -> Result<Import, ImportError> {
    let file = serde_json::from_str::<LayoutFile>(&to_json(text))?;

    let mut lost = Vec::new();
    let mut rows = Vec::new();
    for (y, row) in file.layout.fingers.iter().enumerate() {
        let place = format!("row {}", y + 1);
        let mut keys = read_row(row, &place, &mut lost)?;
        let fingers = file.fingermap.get(y).map_or("", String::as_str);
        let fingers = fingers
            .split_whitespace()
            .map(|finger| {
                finger.parse().map_err(|_| ImportError::InvalidFinger {
                    place: place.clone(),
                    finger: finger.into(),
                })
            })
            .collect::<Result<Vec<Finger>, _>>()?;
        while keys.len() > fingers.len() && keys.last() == Some(&(Key::Empty, Key::Empty)) {
            keys.pop();
        }
        if fingers.len() < keys.len() {
            return Err(ImportError::NotEnoughFingers {
                place,
                keys: keys.len(),
                fingers: fingers.len(),
            });
        }

        let cells = keys.into_iter().zip(fingers);
        rows.push(
            cells
                .map(|((tap, hold), finger)| Cell { tap, hold, finger })
                .collect::<Vec<_>>(),
        );
    }

    // akl.gg and older versions of mana2 also have three rows with each hand on its own line
    let mut left_halves = None;
    if has_half_rows(&file) {
        let mut halves = rows.into_iter();
        rows = Vec::new();
        let mut lengths = Vec::new();
        while let (Some(mut left), Some(right)) = (halves.next(), halves.next()) {
            lengths.push(left.len());
            left.extend(right);
            rows.push(left);
        }
        left_halves = Some(lengths);
    }

    for row in &mut rows {
        while row
            .last()
            .is_some_and(|c| c.tap.is_empty() && c.hold.is_empty())
        {
            row.pop();
        }
    }
    while rows.last().is_some_and(Vec::is_empty) {
        rows.pop();
    }

    let mut thumbs = [vec![], vec![]];
    for ((row, finger), thumb) in file
        .layout
        .thumbs
        .iter()
        .zip([Finger::LT, Finger::RT])
        .zip(&mut thumbs)
    {
        let keys = read_row(row, "the thumbs", &mut lost)?;
        thumb.extend(
            keys.into_iter()
                .map(|(tap, hold)| Cell { tap, hold, finger }),
        );
    }
    if file.layout.thumbs.len() > 2 {
        lost.push("thumb keys after the first two groups".into());
    }

    let board = place_keys(&mut rows, left_halves, thumbs, &file.board, &mut lost)?;
    if !rows.iter().flatten().any(|cell| cell.tap.is_char()) {
        return Err(ImportError::NoKeys);
    }

    // Before the symbols for magic keys are replaced, because combos use those
    let combos = read_combos(&file.combos, &rows, &mut lost);
    let (magic, adaptive) = read_rules(&file.magic, &mut rows, &mut lost)?;
    lost.extend(file.layers.iter().map(|layer| match layer.name.as_str() {
        "" => "a layer without a name".into(),
        name => format!("the {name} layer"),
    }));

    let grid = |key: fn(&Cell) -> &Key| {
        let rows = rows
            .iter()
            .map(|row| row.iter().map(key).cloned().collect());
        rows.collect::<Vec<Vec<Key>>>().into()
    };
    let has_holds = rows.iter().flatten().any(|cell| !cell.hold.is_empty());
    let fingers = rows.iter().map(|r| r.iter().map(|c| c.finger).collect());

    let mut dof = DofInternal::try_from(DofIntermediate {
        name: String::new(),
        authors: None,
        board,
        year: None,
        description: None,
        languages: None,
        link: None,
        layers: BTreeMap::from([("main".into(), grid(|cell| &cell.tap))]),
        anchor: None,
        magic: Some(magic),
        adaptive: Some(adaptive),
        dead: None,
        hold: has_holds.then(|| BTreeMap::from([("main".into(), grid(|cell| &cell.hold))])),
        combos: None,
        fingering: Some(ParsedFingering::Explicit(
            fingers.collect::<Vec<Vec<_>>>().into(),
        )),
    })?;
    if !combos.is_empty() {
        dof.combos = Combos(BTreeMap::from([("main".into(), combos)]));
    }

    Ok(Import {
        dof: Dof::from(dof),
        lost,
    })
}

/// Replaces comments and trailing commas with spaces, so that errors have the right line and column.
fn to_json(text: &str) -> String {
    let mut json = text.as_bytes().to_vec();
    let mut comma = None;
    let mut i = 0;

    while i < json.len() {
        match json[i] {
            b'"' => {
                comma = None;
                i += 1;
                while i < json.len() && json[i] != b'"' {
                    i += if json[i] == b'\\' { 2 } else { 1 };
                }
            }
            b'/' if text[i..].starts_with("//") || text[i..].starts_with("/*") => {
                let end = if text[i..].starts_with("//") {
                    text[i..].find('\n')
                } else {
                    text[i + 2..].find("*/").map(|end| end + 4)
                };
                let end = end.map_or(json.len(), |end| i + end);
                for byte in &mut json[i..end] {
                    if *byte != b'\n' {
                        *byte = b' ';
                    }
                }
                i = end;
                continue;
            }
            b',' => comma = Some(i),
            b'}' | b']' => {
                if let Some(comma) = comma.take() {
                    json[comma] = b' ';
                }
            }
            byte if byte.is_ascii_whitespace() => {}
            _ => comma = None,
        }
        i += 1;
    }

    String::from_utf8(json).expect("only whole characters are replaced")
}

fn has_half_rows(file: &LayoutFile) -> bool {
    let is_half = |(y, row): (usize, &String)| {
        let mut fingers = row.split_whitespace().map(str::parse::<Finger>).peekable();
        fingers.peek().is_some()
            && fingers.all(|f| f.is_ok_and(|f| f.is_on_left_hand() == y.is_multiple_of(2)))
    };

    file.layout.fingers.len() == 6
        && file.fingermap.len() == 6
        && file.fingermap.iter().enumerate().all(is_half)
}

/// Reads what each key in a row does when it's tapped and held.
fn read_row(
    row: &str,
    place: &str,
    lost: &mut Vec<String>,
) -> Result<Vec<(Key, Key)>, ImportError> {
    let mut words = row.split_ascii_whitespace();
    let mut keys = Vec::new();

    while let Some(word) = words.next() {
        let close = match word.as_bytes() {
            [b'(', _, ..] => ')',
            [b'<', _, ..] => '>',
            _ => {
                keys.push((read_key(word, place, lost)?, Key::Empty));
                continue;
            }
        };

        let mut group = vec![word];
        let error = |group: &[&str]| ImportError::InvalidGroup {
            place: place.into(),
            group: group.join(" "),
        };
        while !group
            .last()
            .is_some_and(|w| w.len() > 1 && w.ends_with(close))
        {
            group.push(words.next().ok_or_else(|| error(&group))?);
        }

        let text = group.join(" ");
        let inner = &text[1..text.len() - 1];
        let (tap, other_hand, hold) = match inner.split(' ').collect::<Vec<_>>()[..] {
            [tap, other_hand] if close == '>' => (tap, Some(other_hand), None),
            [tap, hold] if close == ')' => (tap, None, Some(hold)),
            [tap, other_hand, hold]
                if close == ')'
                    && let Some(tap) = tap.strip_prefix('<')
                    && let Some(other_hand) = other_hand.strip_suffix('>') =>
            {
                (tap, Some(other_hand), Some(hold))
            }
            _ => return Err(error(&group)),
        };

        if let Some(other_hand) = other_hand {
            read_key(other_hand, place, lost)?;
            lost.push(format!(
                "{other_hand} on the {tap} key, which is only for after a key on the other hand"
            ));
        }
        let mut hold = match hold {
            Some(hold) => read_key(hold, place, lost)?,
            None => Key::Empty,
        };
        if hold == Key::Special(SpecialKey::Repeat) {
            lost.push(format!("the repeat key on the hold of {tap}"));
            hold = Key::Empty;
        }
        keys.push((read_key(tap, place, lost)?, hold));
    }

    Ok(keys)
}

fn read_key(text: &str, place: &str, lost: &mut Vec<String>) -> Result<Key, ImportError> {
    let mut chars = text.chars();

    match (text, chars.next(), chars.next()) {
        ("skip", ..) => Ok(Key::Empty),
        ("space" | "␣", ..) => Ok(Key::Special(SpecialKey::Space)),
        ("repeat", ..) => Ok(Key::Special(SpecialKey::Repeat)),
        ("$shift", ..) => Ok(Key::Special(SpecialKey::Shift)),
        (_, Some(c), None) if !c.is_whitespace() => Ok(Key::Char(c)),
        (_, Some('$'), Some(_)) => {
            lost.push(format!("the key for the {} layer", &text[1..]));
            Ok(Key::Empty)
        }
        _ => Err(ImportError::InvalidKey {
            place: place.into(),
            key: text.into(),
        }),
    }
}

/// Adds the thumb keys to the other rows, and gives the keyboard that all of them are on.
/// `left_halves` has the length of the left half of each row, if the hands are on their own lines.
fn place_keys(
    rows: &mut Vec<Vec<Cell>>,
    left_halves: Option<Vec<usize>>,
    [left, right]: [Vec<Cell>; 2],
    board: &Board,
    lost: &mut Vec<String>,
) -> Result<ParseKeyboard, ImportError> {
    if board.split_angle != 0.0 {
        lost.push("the angle between the hands".into());
    }
    if board.mirror_left_row_stagger {
        lost.push(
            "the mirrored stagger of the left hand, it's the same as on the right hand".into(),
        );
    }

    let stagger = &board.row_or_column_stagger;
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let mut positions = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let row = (0..row.len()).map(|x| {
            let left = left_halves.as_ref().map(|halves| halves[y]);
            // With half rows there can be an offset for each half, or just for the whole rows
            let i = match (board.is_row_staggered, left) {
                (true, Some(left)) if stagger.len() > rows.len() => 2 * y + usize::from(x >= left),
                (true, _) => y,
                (false, Some(left)) if stagger.len() < width && x >= left => x - left,
                (false, _) => x,
            };
            let offset = *stagger.get(i).ok_or(ImportError::NotEnoughStagger {
                line: if board.is_row_staggered {
                    "row"
                } else {
                    "column"
                },
                offsets: stagger.len(),
            })?;

            Ok(match board.is_row_staggered {
                true => (x as f64 + offset, y as f64),
                false => (x as f64, y as f64 + offset),
            })
        });
        positions.push(row.collect::<Result<Vec<_>, ImportError>>()?);
    }

    // On these, space is the third key from the anchor
    let thumb_start = match left.len() {
        0 => Some(2),
        len => 3usize.checked_sub(len),
    };
    if let Some(start) = thumb_start
        && start + left.len() + right.len() <= 7
        && let Some(form_factor) = [FormFactor::Ansi, FormFactor::Iso]
            .into_iter()
            .find(|form_factor| is_on(form_factor, &positions))
    {
        if !left.is_empty() || !right.is_empty() {
            let gap = (0..start).map(|_| Cell {
                tap: Key::Empty,
                hold: Key::Empty,
                finger: Finger::LT,
            });
            rows.push(gap.chain(left).chain(right).collect());
        }
        return Ok(ParseKeyboard::Named(form_factor));
    }

    // Thumb keys don't have a position in the file, so they're below the middle
    let hands = rows.iter().filter_map(|row| {
        let first = row.iter().position(|cell| cell.finger.is_on_right_hand());
        first.or(Some(row.len()).filter(|len| *len > 0))
    });
    let middle = hands.min().unwrap_or(0) as f64;
    let y = positions.iter().flatten().map(|(_, y)| *y);
    let y = y.fold(0.0, f64::max) + 1.0;
    let thumbs = left.into_iter().chain(right).collect::<Vec<_>>();
    if !thumbs.is_empty() {
        let left = thumbs.iter().filter(|cell| cell.finger == Finger::LT);
        let start = middle - left.count() as f64;
        positions.push((0..thumbs.len()).map(|x| (start + x as f64, y)).collect());
        rows.push(thumbs);
    }

    let left_most = positions.iter().flatten().map(|(x, _)| *x);
    let left_most = left_most.fold(0.0, f64::min);
    let round = |position: f64| (position * 1000.0).round() / 1000.0;
    let keys = positions.into_iter().map(|row| {
        row.into_iter()
            .map(|(x, y)| PhysicalKey::xy(round(x - left_most), round(y)))
            .collect()
    });

    Ok(ParseKeyboard::Full(keys.collect::<Vec<Vec<_>>>().into()))
}

/// Whether three rows of keys are in the same place as the letters on a keyboard.
fn is_on(form_factor: &FormFactor, positions: &[Vec<(f64, f64)>]) -> bool {
    let keyboard = PhysicalKeyboard::try_from(form_factor.clone())
        .expect("only custom form factors don't have a keyboard");
    let keys = keyboard.inner();
    let first = &keys[1][1];

    positions.len() == 3
        && positions.iter().zip(&keys[1..]).all(|(row, keys)| {
            row.iter().enumerate().all(|(i, (x, y))| {
                keys.get(i + 1).is_some_and(|key| {
                    (key.x() - first.x() - x).abs() < 0.001
                        && (key.y() - first.y() - y).abs() < 0.001
                })
            })
        })
}

fn read_combos(
    combos: &[Combo],
    rows: &[Vec<Cell>],
    lost: &mut Vec<String>,
) -> Vec<(Vec<Pos>, Key)> {
    let mut positions = HashMap::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, cell) in row.iter().enumerate() {
            if let Some(c) = typed_char(&cell.tap) {
                positions.entry(c).or_insert(Pos::new(y, x));
            }
        }
    }

    let mut read = Vec::new();
    let mut seen = HashSet::new();
    for Combo { inputs, output } in combos {
        let inputs = inputs.as_slice();
        let keys = match inputs {
            [keys] => keys.chars().map(|c| positions.get(&c).copied()).collect(),
            _ => None,
        };
        let keys = keys.filter(|keys: &Vec<_>| {
            let unique = keys.iter().map(|pos| (pos.row(), pos.col()));
            let unique = unique.collect::<BTreeSet<_>>();
            keys.len() > 1 && unique.len() == keys.len() && seen.insert(unique)
        });

        let mut chars = output.chars();
        match (keys, chars.next(), chars.next()) {
            (Some(keys), Some(c), None) => read.push((keys, char_key(c))),
            (Some(keys), Some(_), Some(_)) => read.push((keys, Key::Word(output.clone()))),
            _ => lost.push(format!("the combo {} -> {output}", inputs.join(", "))),
        }
    }

    read
}

fn typed_char(key: &Key) -> Option<char> {
    match key {
        Key::Special(SpecialKey::Space) => Some(' '),
        key => key.char_output(),
    }
}

fn char_key(c: char) -> Key {
    match c {
        ' ' => Key::Special(SpecialKey::Space),
        c => Key::Char(c),
    }
}

/// What each key types after some text.
type Rules = BTreeMap<char, BTreeMap<String, String>>;

/// Replaces the symbols of magic, repeat and duplicate keys by what they are.
fn read_rules(
    file: &super::Magic,
    rows: &mut [Vec<Cell>],
    lost: &mut Vec<String>,
) -> Result<(Magic, Adaptive), ImportError> {
    let mut amounts = HashMap::<char, usize>::new();
    for c in rows.iter().flatten().filter_map(|c| typed_char(&c.tap)) {
        *amounts.entry(c).or_default() += 1;
    }

    let mut lose = |reason: &str, rules: Vec<String>| {
        if !rules.is_empty() {
            lost.push(format!("{reason}: {}", rules.join(", ")));
        }
    };

    let holds = rows.iter().flatten().filter_map(|c| typed_char(&c.hold));
    let holds = holds.collect::<HashSet<_>>();
    let mut read = Vec::new();
    let mut on_hold = Vec::new();
    let mut without_key = Vec::new();
    let mut other = Vec::new();
    for Rule { inputs, output } in &file.rules {
        if inputs.as_slice().is_empty() {
            other.push(format!(" -> {output}"));
        }
        for input in inputs.as_slice() {
            let mut lead = input.chars();
            let key = lead.next_back();
            let lead = lead.as_str();

            let list = match (key, output.strip_prefix(lead)) {
                (Some(key), _) if !amounts.contains_key(&key) && holds.contains(&key) => {
                    &mut on_hold
                }
                (Some(key), _) if !amounts.contains_key(&key) => &mut without_key,
                (Some(key), Some(output)) if !lead.is_empty() => {
                    read.push((lead, key, output));
                    continue;
                }
                _ => &mut other,
            };
            list.push(format!("{input} -> {output}"));
        }
    }
    lose("rules that change more than what one key types", other);
    lose("rules for a key that isn't on the layout", without_key);
    lose(
        "rules for a character on a hold, which can't have rules",
        on_hold,
    );

    // A .dof ignores the case of a lead, so there can only be one of them
    let mut leads = HashMap::new();
    for (lead, ..) in &read {
        let lower = lowercase(lead);
        if lower == *lead {
            leads.insert(lower, *lead);
        } else {
            leads.entry(lower).or_insert(*lead);
        }
    }
    let mut rules = Rules::new();
    let mut other_case = Vec::new();
    for (lead, key, output) in read {
        if leads[&lowercase(lead)] == lead {
            let rules = rules.entry(key).or_default();
            rules.insert(lead.into(), output.into());
        } else {
            other_case.push(format!("{lead}{key} -> {lead}{output}"));
        }
    }
    lose(
        "rules after an uppercase letter that has other rules in lowercase",
        other_case,
    );

    let is_itself = |key: char, output: &str| output.chars().eq([key]);
    let is_symbol =
        |c: &char| !(PUNCTUATION.contains(*c) || c.is_alphanumeric()) || c.is_uppercase();
    let mut symbols = HashSet::new();
    // Keys that turn out to be a symbol can't be in a swap, which can leave other keys with a rule
    let (swaps, swapped) = loop {
        let swaps = find_swaps(&rules, |c| {
            c != ' ' && !symbols.contains(&c) && amounts.get(&c) == Some(&1)
        });
        let swapped = swaps
            .iter()
            .flat_map(|(lead, swaps)| swaps.circles.iter().flatten().map(|c| (lead.clone(), *c)))
            .collect::<HashSet<_>>();
        let has_other_rules = |(key, rules): &(&char, &BTreeMap<String, String>)| {
            rules.iter().any(|(lead, output)| {
                !is_itself(**key, output) && !swapped.contains(&(lowercase(lead), **key))
            })
        };

        let known = symbols.len();
        let new = rules.iter().filter(has_other_rules).map(|(key, _)| *key);
        symbols.extend(new.filter(is_symbol));
        if symbols.len() == known {
            break (swaps, swapped);
        }
    };

    let has_symbol = |text: &str| text.chars().any(|c| symbols.contains(&c));
    let is_swapped = |lead: &str, key: char| swapped.contains(&(lead.into(), key));
    let mut after_symbol = Vec::new();
    let mut one_way = Vec::new();
    let mut after_longer = Vec::new();
    for (key, rules) in &mut rules {
        rules.retain(|lead, output| {
            let rule = || format!("{lead}{key} -> {lead}{output}");
            let changes = !is_itself(*key, output);
            if has_symbol(lead) {
                after_symbol.extend(changes.then(rule));
                return false;
            }
            if changes && !symbols.contains(key) && !is_swapped(&lowercase(lead), *key) {
                one_way.push(rule());
            }
            true
        });
    }

    let mut adaptive = Adaptive::default();
    let mut in_swaps = HashSet::new();
    let mut uppercase = BTreeSet::new();
    let lengths = swaps.keys().map(String::len).collect();
    for (lower, Swaps { outputs, circles }) in &swaps {
        let lead = leads[lower];
        if has_symbol(lead) {
            continue;
        }

        for (key, output) in outputs {
            let is_lost = key != output && !is_swapped(lower, *key);
            if is_lost
                && !rules[key].contains_key(lead)
                && shorter_leads(lower, &lengths).any(|lead| is_swapped(lead, *key))
            {
                after_longer.push(format!("{lead}{key} -> {lead}{output}"));
            }
        }

        let mut shorter = shorter_leads(lower, &lengths);
        let shorter = shorter.find_map(|lead| Some(&swaps.get(lead)?.circles));
        if circles != shorter.unwrap_or(&Vec::new()) {
            in_swaps.extend(circles.iter().flatten().copied());
            if lead != lower {
                uppercase.insert(lead);
            }
            let circles = circles
                .iter()
                .map(|s| s.iter().map(|c| Key::Char(*c)).collect());
            adaptive.add_rule(lower, circles.collect())?;
        }
    }
    lose("rules for after a magic key", after_symbol);
    lose(
        "rules for a letter or punctuation key that doesn't trade places with another key",
        one_way,
    );
    lose(
        "swaps that a longer rule for one of the keys breaks",
        after_longer,
    );

    let letters = rows
        .iter()
        .flatten()
        .flat_map(|cell| [&cell.tap, &cell.hold].map(|key| (key.char_output(), cell.finger)))
        .filter_map(|(c, finger)| Some((c?, finger.hand())))
        .filter(|(c, _)| c.is_alphabetic() && !symbols.contains(c))
        .collect::<Vec<_>>();
    let no_rules = BTreeMap::new();
    let mut keys = HashMap::new();
    let mut magic_keys = Vec::new();
    let mut replaced = Vec::new();

    for cell in rows.iter_mut().flatten() {
        let Key::Char(symbol) = cell.tap else {
            continue;
        };
        if !symbols.contains(&symbol) {
            continue;
        }

        let rules = rules.get(&symbol).unwrap_or(&no_rules);
        // Rules for just a few letters are more likely to be a magic key that happens to look like
        // something else
        let hand = cell.finger.hand();
        let has_all_letters = |except: Option<char>, both_hands: bool| {
            let mut letters = letters
                .iter()
                .filter(|(c, other)| Some(*c) != except && (both_hands || *other != hand))
                .peekable();
            letters.peek().is_some() && letters.all(|(c, _)| rules.contains_key(&c.to_string()))
        };

        cell.tap = keys
            .entry(symbol)
            .or_insert_with(|| {
                if symbol.is_ascii_punctuation() && !SYMBOLS.contains(&symbol) {
                    replaced.push(symbol.to_string());
                }

                if rules.iter().all(|(lead, output)| lead == output) && has_all_letters(None, true)
                {
                    return Key::Special(SpecialKey::Repeat);
                }

                let mut outputs = rules.values().flat_map(|output| output.chars());
                if let Some(c) = outputs.next()
                    && rules.values().all(|output| output.chars().eq([c]))
                    && !symbols.contains(&c)
                    && !in_swaps.contains(&c)
                    && (has_all_letters(Some(c), true) || has_all_letters(Some(c), false))
                {
                    return char_key(c);
                }

                let label = match magic_keys.len() {
                    0 => "mgc".into(),
                    amount => format!("mgc{}", amount + 1),
                };
                let mut key = MagicKey::new(&label);
                for (lead, output) in rules {
                    let lower = lowercase(lead);
                    key.add_rule(&lower, output);
                    if lower != *lead {
                        uppercase.insert(lead);
                    }
                }
                magic_keys.push(key);
                Key::Magic { label }
            })
            .clone();
    }
    lose(
        "characters that nothing types anymore, because the rules for their key replace them",
        replaced,
    );
    lose(
        "that rules are only for uppercase, they also work after the lowercase of",
        uppercase.into_iter().map(String::from).collect(),
    );

    Ok((Magic::new(&magic_keys), adaptive))
}

struct Swaps {
    /// What keys type, also because of a rule with a shorter lead.
    outputs: BTreeMap<char, char>,
    /// Keys that trade places, or rotate if there are more than two.
    circles: Vec<Vec<char>>,
}

/// Finds the swaps after each lead, in lowercase.
fn find_swaps(rules: &Rules, can_swap: impl Fn(char) -> bool) -> BTreeMap<String, Swaps> {
    let mut leads = BTreeMap::<String, BTreeMap<char, char>>::new();
    for (key, rules) in rules.iter().filter(|(key, _)| can_swap(**key)) {
        for (lead, output) in rules {
            let mut chars = output.chars();
            let output = match (chars.next(), chars.next()) {
                (Some(output), None) if can_swap(output) => output,
                _ => *key,
            };
            let outputs = leads.entry(lowercase(lead)).or_default();
            outputs.insert(*key, output);
        }
    }

    // In a .dof only the swaps of the longest lead apply, so those need the other ones too
    let lengths = leads.keys().map(String::len).collect();
    let with_shorter = |(lead, outputs): (&String, &BTreeMap<char, char>)| {
        let mut outputs = outputs.clone();
        for shorter in shorter_leads(lead, &lengths).filter_map(|lead| leads.get(lead)) {
            for (key, output) in shorter {
                outputs.entry(*key).or_insert(*output);
            }
        }

        let circles = find_circles(&outputs);
        (lead.clone(), Swaps { outputs, circles })
    };
    leads.iter().map(with_shorter).collect()
}

/// The ends of a lead that could also be one, longest first.
fn shorter_leads<'a>(lead: &'a str, lengths: &BTreeSet<usize>) -> impl Iterator<Item = &'a str> {
    let lengths = lengths.range(..lead.len()).rev();
    lengths.filter_map(|length| lead.get(lead.len() - length..))
}

fn find_circles(outputs: &BTreeMap<char, char>) -> Vec<Vec<char>> {
    let mut circles = Vec::new();
    let mut seen = HashSet::new();

    for &start in outputs.keys() {
        let mut path = Vec::new();
        let mut key = start;
        while seen.insert(key) {
            path.push(key);
            key = *outputs.get(&key).unwrap_or(&key);
        }

        let circle = path.iter().position(|c| *c == key).map(|i| &path[i..]);
        circles.extend(circle.filter(|c| c.len() > 1).map(<[_]>::to_vec));
    }

    circles
}

// The same as what libdof does with the text before a rule
fn lowercase(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}
