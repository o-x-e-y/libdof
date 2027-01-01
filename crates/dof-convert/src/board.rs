//! Finds a place for the keys of a layout on another keyboard.

use std::ops::Range;

use libdof::{
    Dof, Keyboard,
    dofinitions::{Finger, Key},
    interaction::Pos,
};

use crate::ExportError;

/// Not having a place for a key is as bad as moving this many keys to the finger next to it.
const NO_PLACE: usize = 2;

/// The columns that a hand is on. Boards can have more on both sides.
const HAND_COLUMNS: usize = 5;

/// The index of the key on the keyboard for each key of the layout.
type Positions = Vec<Vec<Option<usize>>>;

/// A keyboard, with the keys in the order that the firmware has them.
pub struct Board {
    /// The indices of the keys that are next to each other.
    pub rows: Vec<Range<usize>>,
    /// What the physical layout is called in devicetree.
    pub label: Option<String>,
    /// Keys that are not in the same column as on the layout, because there was no room.
    pub moved: Vec<Pos>,
    positions: Positions,
}

/// Where a key is, in units of a normal key.
struct BoardKey {
    x: f64,
    y: f64,
    width: f64,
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
        Self {
            rows,
            label: None,
            moved: Vec::new(),
            positions,
        }
    }

    /// Reads a devicetree file with a `zmk,physical-layout`, and puts the keys of the layout on it.
    pub fn from_devicetree(text: &str, dof: &Dof) -> Result<Self, ExportError> {
        let (label, keys) = parse(text)?;
        let mut rows = Vec::<Range<usize>>::new();
        for (i, key) in keys.iter().enumerate() {
            match rows.last_mut() {
                Some(row) if key.middle > keys[i - 1].middle => row.end = i + 1,
                _ => rows.push(i..i + 1),
            }
        }

        let (positions, moved) = match exact(&keys, dof) {
            Some(positions) => (positions, Vec::new()),
            None => by_finger(&keys, &rows, dof)?,
        };
        Ok(Self {
            rows,
            label,
            moved,
            positions,
        })
    }

    pub fn position(&self, pos: Pos) -> Option<usize> {
        *self.positions.get(pos.row())?.get(pos.col())?
    }

    pub fn len(&self) -> usize {
        self.rows.last().map_or(0, |row| row.end)
    }
}

fn parse(text: &str) -> Result<(Option<String>, Vec<BoardKey>), ExportError> {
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

    // The node starts with `label: name {`
    let before = text.split("\"zmk,physical-layout\"").next();
    let label = before.and_then(|text| {
        let (text, _) = text.rsplit_once('{')?;
        text.rsplit_once(':')?.0.split_whitespace().next_back()
    });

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
            width: *w,
            middle: rx + from_x * cos - from_y * sin,
            is_rotated: *rotation != 0.0,
        });
    }
    match keys.is_empty() {
        true => invalid("its physical layout has no keys".into()),
        false => Ok((label.map(String::from), keys)),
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
fn exact(keys: &[BoardKey], dof: &Dof) -> Option<Positions> {
    let is_near = |a: f64, b: f64| (a - b).abs() < 0.01;
    let rows = dof.board().rows().zip(dof.fingering().rows()).enumerate();
    let used = rows.flat_map(|(y, (row, fingers))| {
        let keys = row.iter().zip(fingers).enumerate();
        keys.map(move |(x, (key, finger))| (Pos::new(y, x), key, finger.is_thumb()))
    });
    let used = used
        .filter(|(pos, ..)| is_used(dof, *pos))
        .collect::<Vec<_>>();

    // The place of every key if the layout is moved, or nothing if a letter doesn't have one
    let moved = |right: f64, down: f64| {
        let mut places = Vec::new();
        let mut same = 0;
        for (pos, key, is_thumb) in &used {
            let (x, y) = (key.x() + right, key.y() + down);
            let is_same = |other: &BoardKey| {
                is_near(other.x, x)
                    && is_near(other.y, y)
                    && (*is_thumb || is_near(other.width, key.width()))
            };
            if let Some(place) = keys.iter().position(is_same) {
                places.push((*pos, place));
                same += 1;
                continue;
            }
            if !is_thumb {
                return None;
            }

            // The size of the keys in the bottom row is different on almost every keyboard
            let from_key = |other: &BoardKey| {
                let middle = other.x + other.width / 2.0;
                (middle - x - key.width() / 2.0).abs()
            };
            let nearest = keys
                .iter()
                .enumerate()
                .filter(|(place, other)| {
                    is_near(other.y, y) && places.iter().all(|(_, taken)| taken != place)
                })
                .min_by(|(_, a), (_, b)| from_key(a).total_cmp(&from_key(b)));
            places.extend(nearest.map(|(place, _)| (*pos, place)));
        }
        Some((same, right, places))
    };

    let (_, first, _) = used.iter().find(|(.., is_thumb)| !is_thumb)?;
    let mut fits = keys
        .iter()
        .filter_map(|key| moved(key.x - first.x(), key.y - first.y()))
        .collect::<Vec<_>>();
    let most = fits.iter().map(|(same, ..)| *same).max()?;
    fits.retain(|(same, ..)| *same == most);

    // Without stagger every place looks the same. With it only one row fits, and keys further to the
    // side than on the keyboard of the layout are for symbols.
    let is_whole = |x: f64| is_near(x, x.round());
    let is_staggered = used.iter().any(|(_, key, is_thumb)| {
        !is_thumb && is_near(key.width(), 1.0) && !is_whole(key.x() - first.x())
    });
    if fits.len() > 1 && !is_staggered {
        return None;
    }
    let (.., places) = fits
        .into_iter()
        .min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;

    let rows = dof.board().rows().map(|row| vec![None; row.len()]);
    let mut positions = rows.collect::<Vec<_>>();
    for (pos, place) in places {
        positions[pos.row()][pos.col()] = Some(place);
    }
    Some(positions)
}

/// Matches the keys of each hand by row, then by finger as far as they stay in the same order.
fn by_finger(
    keys: &[BoardKey],
    rows: &[Range<usize>],
    dof: &Dof,
) -> Result<(Positions, Vec<Pos>), ExportError> {
    let fingering = dof.fingering().rows().collect::<Vec<_>>();
    let mut positions = fingering
        .iter()
        .map(|row| vec![None; row.len()])
        .collect::<Vec<_>>();
    let mut moved = Vec::new();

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

            let is_used = |pos| is_used(dof, pos);
            let start = best_column(&row, places, hand.pinky, is_used);
            let mut free = places.clone();
            let mut left = Vec::new();
            for (i, (key, finger)) in row.iter().enumerate() {
                let column = start + i as isize;
                match place_at(places, hand.pinky, column) {
                    Some(place) => {
                        positions[key.row()][key.col()] = Some(place);
                        free[column as usize] = None;
                    }
                    None if is_used(*key) => left.push((*key, *finger)),
                    None => {}
                }
            }

            for (key, finger) in left {
                let letters = hand.pinky..hand.pinky + HAND_COLUMNS;
                let inner = letters.end..places.len();
                let outer = (0..hand.pinky).rev();
                let columns = match finger.is_pinky() {
                    true => letters.chain(outer).chain(inner).collect::<Vec<_>>(),
                    false => letters.chain(inner).chain(outer).collect(),
                };
                let is_free = |column: &usize| {
                    let place = free.get(*column).copied().flatten();
                    place.is_some_and(|place| {
                        *column < hand.pinky + HAND_COLUMNS || !hand.thumb.contains(&place)
                    })
                };
                let Some(column) = columns.into_iter().find(is_free) else {
                    continue;
                };
                positions[key.row()][key.col()] = free[column].take();
                // With an angle mod, the innermost key is what the pinky has on a split keyboard
                let is_angle_mod = column == hand.pinky && row.iter().all(|(_, f)| !f.is_pinky());
                if !is_angle_mod {
                    moved.push(key);
                }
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

    Ok((positions, moved))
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

        let in_columns = |row: &Vec<usize>| {
            let key_in = |column: &f64| {
                let mut row = row.iter().copied();
                row.find(|key| (from_middle(*key) - column).abs() < 0.5)
            };
            columns.iter().map(key_in).collect::<Vec<_>>()
        };

        // Without the thumb row. Some boards have an extra key next to only one of the rows.
        let above = &rows[..rows.len().saturating_sub(1)];
        let is_column = |column: usize| {
            let keys = above.iter().filter(|row| in_columns(row)[column].is_some());
            keys.count() > 1
        };
        let outer = (0..columns.len()).take_while(|column| !is_column(*column));
        let outer = outer.count();
        let whole = (outer..columns.len()).filter(|column| is_column(*column));
        let pinky = outer + usize::from(whole.count() > HAND_COLUMNS);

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

/// The key in a column that a finger can reach from its home row.
fn place_at(places: &[Option<usize>], pinky: usize, column: isize) -> Option<usize> {
    let column = usize::try_from(column).ok()?;
    let is_reachable = column < pinky + HAND_COLUMNS;
    places
        .get(column)
        .copied()
        .flatten()
        .filter(|_| is_reachable)
}

/// Where to put the first key of a row, so that most keys are for the same finger as on the layout. The
/// keys after it follow in the same order.
fn best_column(
    row: &[(Pos, Finger)],
    places: &[Option<usize>],
    pinky: usize,
    is_used: impl Fn(Pos) -> bool,
) -> isize {
    // Pinky 0 to index 3
    let finger_of = |finger: Finger| match finger {
        _ if finger.is_pinky() => 0,
        _ if finger.is_ring() => 1,
        _ if finger.is_middle() => 2,
        _ => 3_usize,
    };
    let cost = |start: isize| {
        let keys = row.iter().enumerate();
        let costs = keys
            .filter(|(_, (key, _))| is_used(*key))
            .map(|(i, (_, finger))| {
                let column = start + i as isize;
                let on_column = (column as usize).saturating_sub(pinky).min(3);
                place_at(places, pinky, column)
                    .map_or(NO_PLACE, |_| finger_of(*finger).abs_diff(on_column))
            });
        costs.sum::<usize>()
    };

    let home = pinky as isize;
    let starts = -(row.len() as isize)..=(places.len() as isize);
    let best = starts.min_by_key(|start| (cost(*start), (start - home).abs()));
    best.unwrap_or(home)
}
