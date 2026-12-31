//! Finds a place for the keys of a layout on another keyboard.

use std::ops::Range;

use libdof::{
    Dof, Keyboard,
    dofinitions::{Finger, Key},
    interaction::Pos,
};

use crate::ExportError;

/// Costs for putting a key on another place than where its finger is. Leaving out one key is better
/// than moving more than two keys to another finger, since it gets a free place afterwards.
const OTHER_FINGER: f64 = 1.0;
const NO_PLACE: f64 = 2.0;
/// Decides between places for the same finger.
const NOT_HOME: f64 = 0.01;

/// The columns that a hand is on. Boards can have more on both sides.
const HAND_COLUMNS: usize = 5;

/// A keyboard, with the keys in the order that the firmware has them.
pub struct Board {
    /// The indices of the keys that are next to each other.
    pub rows: Vec<Range<usize>>,
    positions: Vec<Vec<Option<usize>>>,
}

/// Where a key is, in units of a normal key.
struct BoardKey {
    x: f64,
    y: f64,
    /// The middle, which can be somewhere else if the key is rotated.
    middle: f64,
    is_rotated: bool,
}

/// What one hand can press.
struct HandKeys {
    /// The rows for the fingers from the top to the bottom, with the outermost column first.
    fingers: Vec<Vec<Option<usize>>>,
    /// The column that the pinky is on.
    pinky: usize,
    /// The keys for the thumb, with the innermost one first.
    thumb: Vec<usize>,
}

impl Board {
    /// The keys of the layout itself, in reading order.
    pub fn of_layout(dof: &Dof) -> Self {
        let mut rows = Vec::new();
        let mut positions = Vec::new();
        let mut start = 0;
        for row in dof.main_layer().rows() {
            let end = start + row.len();
            positions.push((start..end).map(Some).collect());
            rows.push(start..end);
            start = end;
        }
        Self { rows, positions }
    }

    /// Reads a devicetree file with a `zmk,physical-layout`, and puts the keys of the layout on it.
    pub fn from_devicetree(text: &str, dof: &Dof) -> Result<Self, ExportError> {
        let keys = parse(text)?;
        let mut rows = Vec::<Range<usize>>::new();
        for (i, key) in keys.iter().enumerate() {
            match rows.last_mut() {
                Some(row) if key.middle > keys[i - 1].middle => row.end = i + 1,
                _ => rows.push(i..i + 1),
            }
        }

        let positions = match exact(&keys, dof) {
            Some(positions) => positions,
            None => by_finger(&keys, &rows, dof)?,
        };
        Ok(Self { rows, positions })
    }

    pub fn position(&self, pos: Pos) -> Option<usize> {
        *self.positions.get(pos.row())?.get(pos.col())?
    }

    pub fn len(&self) -> usize {
        self.rows.last().map_or(0, |row| row.end)
    }
}

fn parse(text: &str) -> Result<Vec<BoardKey>, ExportError> {
    let text = without_comments(text);
    let invalid = |reason: String| Err(ExportError::InvalidBoard(reason));

    match text.matches("\"zmk,physical-layout\"").count() {
        1 => {}
        0 => return invalid("it has no zmk,physical-layout".into()),
        n => {
            return invalid(format!(
                "it has {n} physical layouts, keep only the one you use"
            ));
        }
    }

    let mut keys = Vec::new();
    for key in text.split("&key_physical_attrs").skip(1) {
        let numbers = key.split('>').next().unwrap_or_default();
        let parsed = numbers
            .replace(['(', ')'], " ")
            .split_whitespace()
            .map(|n| Some(f64::from(n.parse::<i32>().ok()?) / 100.0))
            .collect::<Option<Vec<_>>>();
        let Some([w, h, x, y, rotation, rx, ry]) = parsed.as_deref() else {
            return invalid(format!("can't read the key {}", numbers.trim()));
        };

        let (sin, cos) = rotation.to_radians().sin_cos();
        let (from_x, from_y) = (x + w / 2.0 - rx, y + h / 2.0 - ry);
        keys.push(BoardKey {
            x: *x,
            y: *y,
            middle: rx + from_x * cos - from_y * sin,
            is_rotated: *rotation != 0.0,
        });
    }
    match keys.is_empty() {
        true => invalid("its physical layout has no keys".into()),
        false => Ok(keys),
    }
}

fn without_comments(text: &str) -> String {
    let mut parts = text.split("/*");
    let first = parts.next().unwrap_or_default().to_string();
    let text = parts.fold(first, |text, part| {
        text + part.split_once("*/").map_or("", |(_, after)| after)
    });
    let lines = text.lines().map(|line| line.split("//").next());
    lines.flatten().collect::<Vec<_>>().join("\n")
}

/// Whether a key does something on any of the layers.
fn is_used(dof: &Dof, pos: Pos) -> bool {
    let layers = dof.layers().values().chain(dof.holds().values());
    layers
        .filter_map(|layer| layer.get_key(pos).ok())
        .any(|key| !matches!(key, Key::Empty | Key::Transparent))
}

/// For a layout that is made for the same keyboard, or one with more keys around it.
fn exact(keys: &[BoardKey], dof: &Dof) -> Option<Vec<Vec<Option<usize>>>> {
    let moved = |right: f64, down: f64| {
        let find = |x: f64, y: f64| {
            let is_same = |key: &BoardKey| (key.x - x).abs() < 0.01 && (key.y - y).abs() < 0.01;
            keys.iter().position(is_same)
        };
        let rows = dof.board().rows().enumerate();
        rows.map(|(y, row)| {
            let row = row.iter().enumerate();
            row.map(|(x, key)| match find(key.x() + right, key.y() + down) {
                None if is_used(dof, Pos::new(y, x)) => None,
                found => Some(found),
            })
            .collect()
        })
        .collect::<Option<Vec<Vec<_>>>>()
    };

    if let Some(positions) = moved(0.0, 0.0) {
        return Some(positions);
    }

    let rows = dof.board().rows().enumerate();
    let mut layout =
        rows.flat_map(|(y, row)| row.iter().enumerate().map(move |(x, key)| (y, x, key)));
    let (.., first) = layout.find(|(y, x, _)| is_used(dof, Pos::new(*y, *x)))?;
    let mut found = keys
        .iter()
        .filter_map(|key| moved(key.x - first.x(), key.y - first.y()));
    // On a grid it fits in more than one place
    found.next().filter(|_| found.next().is_none())
}

/// Matches the keys of each hand by row, then by finger as far as they stay in the same order.
fn by_finger(
    keys: &[BoardKey],
    rows: &[Range<usize>],
    dof: &Dof,
) -> Result<Vec<Vec<Option<usize>>>, ExportError> {
    let fingering = dof.fingering().rows().collect::<Vec<_>>();
    let mut positions = fingering
        .iter()
        .map(|row| vec![None; row.len()])
        .collect::<Vec<_>>();

    for is_right in [false, true] {
        let hand = HandKeys::new(keys, rows, is_right)?;
        // The keys of the layout on this hand, with the outermost one first
        let on_hand = |y: usize| {
            let row = fingering[y].iter().enumerate();
            let mut row = row
                .filter(|(_, finger)| finger.is_on_right_hand() == is_right)
                .map(|(x, finger)| (Pos::new(y, x), *finger))
                .collect::<Vec<_>>();
            if is_right {
                row.reverse();
            }
            row
        };

        let is_finger_row = |y: &usize| {
            let mut row = on_hand(*y).into_iter();
            row.any(|(_, finger)| finger.is_index() || finger.is_middle())
        };
        let finger_rows = (0..fingering.len()).filter(is_finger_row);
        let finger_rows = finger_rows.collect::<Vec<_>>();
        // Boards can have a row with numbers, so the bottom rows belong together
        for (y, places) in finger_rows.iter().rev().zip(hand.fingers.iter().rev()) {
            let mut row = on_hand(*y);
            row.retain(|(_, finger)| !finger.is_thumb());

            for (key, place) in match_row(&row, places, hand.pinky, |pos| is_used(dof, pos)) {
                positions[key.row()][key.col()] = Some(place);
            }
        }

        let rows = (0..fingering.len()).rev();
        let mut thumbs = rows
            .flat_map(|y| on_hand(y).into_iter().rev())
            .filter(|(_, finger)| finger.is_thumb())
            .map(|(pos, _)| pos)
            .collect::<Vec<_>>();
        if thumbs.len() != hand.thumb.len() {
            thumbs.retain(|pos| is_used(dof, *pos));
        }
        for (pos, place) in thumbs.iter().zip(&hand.thumb) {
            positions[pos.row()][pos.col()] = Some(*place);
        }
    }

    Ok(positions)
}

impl HandKeys {
    fn new(keys: &[BoardKey], rows: &[Range<usize>], is_right: bool) -> Result<Self, ExportError> {
        let middles = keys.iter().map(|key| key.middle);
        let left = middles.clone().fold(f64::INFINITY, f64::min);
        let right = middles.fold(f64::NEG_INFINITY, f64::max);
        let middle = (left + right) / 2.0;
        let from_middle = |key: usize| (keys[key].middle - middle).abs();

        let rows = rows
            .iter()
            .map(|row| {
                let on_hand = |key: &usize| (keys[*key].middle > middle) == is_right;
                let mut row = row.clone().filter(on_hand).collect::<Vec<_>>();
                if is_right {
                    row.reverse();
                }
                row
            })
            .collect::<Vec<_>>();

        let longest = rows.iter().rev().max_by_key(|row| row.len());
        let columns = longest.into_iter().flatten();
        let columns = columns.map(|key| from_middle(*key)).collect::<Vec<_>>();
        let pinky = usize::from(columns.len() > HAND_COLUMNS);

        let in_columns = |row: &Vec<usize>| {
            let key_in = |column: &f64| {
                let mut row = row.iter().copied();
                row.find(|key| (from_middle(*key) - column).abs() < 0.5)
            };
            columns.iter().map(key_in).collect::<Vec<_>>()
        };
        // A row below the letters usually doesn't have a key for the inner column of the index finger
        let is_full = |row: &Vec<usize>| {
            let row = in_columns(row);
            let has = |column| row.get(pinky + column).is_some_and(Option::is_some);
            has(1) && has(HAND_COLUMNS - 1)
        };
        let mut full = (0..rows.len())
            .filter(|y| is_full(&rows[*y]))
            .collect::<Vec<_>>();
        // but on a grid it does
        if full.len() > 3 && full.last() == Some(&(rows.len() - 1)) {
            full.pop();
        }
        let Some(bottom) = full.pop() else {
            return Err(ExportError::InvalidBoard(
                "it needs at least 5 columns for each hand".into(),
            ));
        };
        // Without keys in the corners, the bottom row doesn't have one either
        let bottom = if rows.len() > 3 {
            bottom.max(2)
        } else {
            bottom
        };
        let fingers = rows[..=bottom].iter().map(in_columns).collect::<Vec<_>>();

        let is_staggered = fingers.iter().any(|row| {
            let mut row = row.iter().zip(&columns).skip(pinky).take(HAND_COLUMNS);
            row.any(|(key, column)| {
                key.is_some_and(|key| {
                    !keys[key].is_rotated && (from_middle(key) - column).abs() > 0.2
                })
            })
        });
        if is_staggered {
            return Err(ExportError::InvalidBoard(
                "its rows are staggered, so the layout needs to have the same shape".into(),
            ));
        }

        let mut thumb = rows[bottom + 1..].concat();
        thumb.sort_by(|a, b| from_middle(*a).total_cmp(&from_middle(*b)));
        // Some boards have thumb keys next to the bottom row
        thumb.extend(fingers[bottom].iter().skip(pinky + HAND_COLUMNS).flatten());

        Ok(Self {
            fingers,
            pinky,
            thumb,
        })
    }
}

/// Keys stay in order, unless there are more keys for a finger than places. That's how the bottom row
/// of an angle mod gets back in order: its innermost key goes to the pinky.
fn match_row(
    row: &[(Pos, Finger)],
    places: &[Option<usize>],
    pinky: usize,
    is_used: impl Fn(Pos) -> bool,
) -> Vec<(Pos, usize)> {
    // Pinky 0 to index 3, for keys and for columns
    let finger_of = |finger: Finger| match finger {
        _ if finger.is_pinky() => 0,
        _ if finger.is_ring() => 1,
        _ if finger.is_middle() => 2,
        _ => 3,
    };
    let columns = places.len().min(pinky + HAND_COLUMNS);
    let cost_at = |finger: usize, column: usize| {
        let other = column.saturating_sub(pinky).min(3);
        let is_home = column >= pinky && column < pinky + 4;
        OTHER_FINGER * finger.abs_diff(other) as f64 + if is_home { 0.0 } else { NOT_HOME }
    };
    // The key that is furthest from home goes first
    let cost_without = |key: usize| {
        let finger = finger_of(row[key].1);
        let same = |other: &(Pos, Finger)| finger_of(other.1) == finger;
        let far = match finger {
            0 => row[key + 1..].iter().filter(|other| same(other)).count(),
            _ => row[..key].iter().filter(|other| same(other)).count(),
        };
        match is_used(row[key].0) {
            true => NO_PLACE - NOT_HOME * far as f64,
            false => 0.0,
        }
    };

    // The lowest cost for the first keys on the first columns, and the place of each of those keys
    let mut best = vec![(0.0, Vec::new()); columns + 1];
    for (key, (_, finger)) in row.iter().enumerate() {
        let mut next = Vec::<(f64, Vec<Option<usize>>)>::new();
        for end in 0..=columns {
            let mut options = vec![(best[end].0 + cost_without(key), &best[end].1, None)];
            options.extend(
                (0..end)
                    .filter(|column| places[*column].is_some())
                    .map(|column| {
                        let (cost, before) = &best[column];
                        (
                            cost + cost_at(finger_of(*finger), column),
                            before,
                            Some(column),
                        )
                    }),
            );

            let lowest = options.into_iter().min_by(|a, b| a.0.total_cmp(&b.0));
            let (cost, before, column) =
                lowest.expect("there is always the option without a place");
            next.push((cost, [before.as_slice(), &[column]].concat()));
        }
        best = next;
    }

    let mut chosen = best.pop().expect("there is one more than the columns").1;
    let free_first = (pinky..columns)
        .chain((0..pinky).rev())
        .chain(columns..places.len());
    let free = free_first
        .filter(|column| places[*column].is_some() && !chosen.contains(&Some(*column)))
        .collect::<Vec<_>>();
    let without = (0..row.len()).filter(|key| chosen[*key].is_none() && is_used(row[*key].0));
    for (key, column) in without.collect::<Vec<_>>().into_iter().zip(free) {
        chosen[key] = Some(column);
    }

    let keys = row.iter().zip(chosen);
    keys.filter_map(|((pos, _), column)| Some((*pos, places[column?]?)))
        .collect()
}
