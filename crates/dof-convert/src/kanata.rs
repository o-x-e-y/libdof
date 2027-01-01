//! Kanata has a parser but nothing to write a config with, so this writes the text itself. What the
//! keys are called and whether the result is valid is up to kanata's own parser.

use std::{collections::BTreeSet, fmt::Write};

use kanata_parser::{cfg, keys::str_to_oscode};
use libdof::{
    Dof, Keyboard,
    dofinitions::{FormFactor, Key, OneShot, SpecialKey},
    interaction::Pos,
    keyboard::{PhysicalKey, PhysicalKeyboard},
};

use crate::{Export, ExportError};

/// What the keys of [`FormFactor::Ansi`] are called, in the same order.
const ANSI: [&str; 5] = [
    "grv  1 2 3 4 5 6 7 8 9 0 - = bspc",
    "tab  q w e r t y u i o p [ ] \\",
    "caps a s d f g h j k l ; ' ret",
    "lsft z x c v b n m , . / rsft",
    "lctl lmet lalt spc ralt rmet menu rctl",
];

/// What the keys of [`FormFactor::Iso`] are called, in the same order.
const ISO: [&str; 5] = [
    "grv  1 2 3 4 5 6 7 8 9 0 - = bspc",
    "tab  q w e r t y u i o p [ ] ret",
    "caps a s d f g h j k l ; ' \\",
    "lsft 102d z x c v b n m , . / rsft",
    "lctl lmet lalt spc ralt rmet menu rctl",
];

const COMBO_TIMEOUT_MS: u32 = 50;

const TIMES: &str = "\
;; How long a key has to be held to do something else, and how long a one-shot key waits, in ms.
(defvar
  hold-time 200
  one-shot-time 1000)

";

/// How far back kanata can look.
const MAX_HISTORY: usize = 8;

/// Kanata doesn't remember what it types with `unicode` or `unshift`, but it does remember these
/// keys, which type nothing. Each character gets its own, and all others share the last one.
const MARKERS: [&str; 10] = [
    "nop0", "nop1", "nop2", "nop3", "nop4", "nop5", "nop6", "nop7", "nop8", "nop9",
];

/// Kanata remembers keys and not characters, so shift is in its history too. These look past it.
const TEMPLATES: &str = "\
;; Whether a letter was typed last, also if shift was pressed since.
(deftemplate after (key)
  (or
    (key-history $key 1)
    (and (key-history $key 2) (or (key-history lsft 1) (key-history rsft 1)))))

;; The same for a symbol that is typed without shift,
(deftemplate after-plain (key)
  (or
    (and (key-history $key 1) (not (key-history lsft 2) (key-history rsft 2)))
    (and
      (key-history $key 2)
      (or (key-history lsft 1) (key-history rsft 1))
      (not (key-history lsft 3) (key-history rsft 3)))))

;; and for one that is typed with shift.
(deftemplate after-shifted (key)
  (or
    (and (key-history $key 1) (or (key-history lsft 2) (key-history rsft 2)))
    (and
      (key-history $key 2)
      (or (key-history lsft 1) (key-history rsft 1))
      (or (key-history lsft 3) (key-history rsft 3)))))

";

pub fn export(dof: &Dof) -> Result<Export, ExportError> {
    let mut exporter = Exporter {
        dof,
        aliases: Vec::new(),
        marked: Vec::new(),
        lost: Vec::new(),
    };
    let text = exporter.config();

    cfg::new_from_str(&text, Default::default())
        .map_err(|e| ExportError::InvalidKanata(format!("{e:?}")))?;

    Ok(Export {
        text,
        lost: exporter.lost,
    })
}

/// The key that types a character on a US keyboard, and whether that needs shift.
pub(crate) fn us_key(c: char) -> Option<(char, bool)> {
    if matches!(c, ' ' | '\n' | '\t') {
        return Some((c, false));
    }

    let shifted = ('!'..='~').find(|&base| base != c && Key::Char(base).shifted() == Key::Char(c));

    match shifted {
        Some(base) => Some((base, true)),
        None => (c.is_ascii() && str_to_oscode(&c.to_string()).is_some()).then_some((c, false)),
    }
}

/// The case of a letter doesn't matter in rules, but symbols are different characters with shift.
fn ignores_shift(key: char) -> bool {
    key.is_alphabetic() || key == ' '
}

fn either_shift(recency: usize) -> String {
    format!("(or (key-history lsft {recency}) (key-history rsft {recency}))")
}

fn any(mut checks: Vec<String>) -> Option<String> {
    match checks.len() {
        0 | 1 => checks.pop(),
        _ => Some(format!("(or {})", checks.join(" "))),
    }
}

fn key_name(key: char) -> String {
    match key {
        ' ' => "spc".into(),
        '\n' => "ret".into(),
        '\t' => "tab".into(),
        key => key.into(),
    }
}

/// Where each key of the layout is on a keyboard that kanata has names for.
struct Board {
    names: Vec<Vec<&'static str>>,
    positions: Vec<Vec<Option<(usize, usize)>>>,
    is_exact: bool,
}

impl Board {
    fn new(dof: &Dof) -> Self {
        let boards = match dof.form_factor() {
            FormFactor::Iso => [(FormFactor::Iso, ISO), (FormFactor::Ansi, ANSI)],
            _ => [(FormFactor::Ansi, ANSI), (FormFactor::Iso, ISO)],
        };
        let split = |names: [&'static str; 5]| {
            let rows = names.iter().map(|row| row.split_whitespace().collect());
            rows.collect::<Vec<Vec<_>>>()
        };

        for (form_factor, names) in &boards {
            let keyboard = PhysicalKeyboard::try_from(form_factor.clone())
                .expect("only custom form factors don't have a keyboard");

            let positions = dof
                .board()
                .rows()
                .map(|row| row.iter().map(|key| find(&keyboard, key)).collect())
                .collect::<Vec<Vec<_>>>();

            if positions.iter().flatten().all(Option::is_some) {
                return Self {
                    names: split(*names),
                    positions,
                    is_exact: true,
                };
            }
        }

        // With q in the top left, and thumb keys to the right of the control key
        let names = split(ANSI);
        let positions = dof.main_layer().rows().enumerate().map(|(y, row)| {
            let position = |x| names.get(y + 1)?.get(x + 1).map(|_| (y + 1, x + 1));
            (0..row.len()).map(position).collect()
        });

        Self {
            positions: positions.collect(),
            names,
            is_exact: false,
        }
    }

    fn position(&self, row: usize, column: usize) -> Option<(usize, usize)> {
        *self.positions.get(row)?.get(column)?
    }

    fn name(&self, pos: &Pos) -> Option<&'static str> {
        let (y, x) = self.position(pos.row(), pos.col())?;
        Some(self.names[y][x])
    }
}

fn find(keyboard: &PhysicalKeyboard, key: &PhysicalKey) -> Option<(usize, usize)> {
    let is_same = |other: &PhysicalKey| {
        (key.x() - other.x()).abs() < 0.01 && (key.y() - other.y()).abs() < 0.01
    };

    keyboard
        .rows()
        .enumerate()
        .find_map(|(y, row)| Some((y, row.iter().position(is_same)?)))
}

/// A row for every row of the keyboard, with the columns aligned.
pub(crate) fn grid(rows: &[Vec<String>]) -> String {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells.map(|cell| cell.chars().count()).max().unwrap_or(0)
    };
    let widths = (0..columns).map(width).collect::<Vec<_>>();

    rows.iter().fold(String::new(), |mut grid, row| {
        let cells = row.iter().zip(&widths);
        let line = cells.fold(String::new(), |line, (cell, &width)| {
            format!("{line} {cell:<width$}")
        });
        let _ = writeln!(grid, " {}", line.trim_end());
        grid
    })
}

struct Exporter<'a> {
    dof: &'a Dof,
    /// Kanata only knows an alias after its definition, so these are in order.
    aliases: Vec<(String, String)>,
    /// The characters that have one of the [`MARKERS`].
    marked: Vec<char>,
    lost: Vec<String>,
}

impl Exporter<'_> {
    fn config(&mut self) -> String {
        let board = Board::new(self.dof);
        if !board.is_exact {
            self.lost.push(
                "the shape of the board, the layout is on the letter keys of an ANSI keyboard instead"
                    .into(),
            );
        }

        // There aren't many markers, so rules get them first
        let magic = self.dof.magic().keys().values();
        let leads = magic.flat_map(|key| key.leading());
        for c in leads
            .chain(self.dof.adaptive().leading())
            .flat_map(str::chars)
        {
            if self.is_invisible(c) {
                self.marker(c);
            }
        }

        // Kanata starts on the first layer
        let mut names = self.dof.layers().keys().collect::<Vec<_>>();
        names.retain(|name| *name != "shift");
        names.sort_by_key(|name| *name != "main");

        let mut layers = String::new();
        for name in &names {
            let _ = write!(
                layers,
                "(deflayer {}\n{})\n\n",
                name_of(name),
                self.layer(name, &board)
            );
        }

        let chords = self.chords(&names, &board);

        if !self.dof.dead().is_empty() {
            self.lost.push("the dead keys".into());
        }

        let mut config = format!(
            ";; {}\n;; For a system that is set to US qwerty.\n\n(defcfg\n  process-unmapped-keys yes\n",
            self.dof.name().replace(['\n', '\r'], " ")
        );
        if !chords.is_empty() {
            config += "  concurrent-tap-hold yes\n";
        }

        let names = board.names.iter();
        let names = names.map(|row| row.iter().map(|k| k.to_string()).collect());
        let uses = |text: &str| self.aliases.iter().any(|(_, action)| action.contains(text));
        let _ = write!(
            config,
            ")\n\n{}(defsrc\n{})\n\n{layers}",
            if uses("-time ") { TIMES } else { "" },
            grid(&names.collect::<Vec<_>>())
        );

        if uses("(t! ") {
            config += TEMPLATES;
        }
        if !self.aliases.is_empty() {
            config += "(defalias\n";
            for (name, action) in &self.aliases {
                let _ = writeln!(config, "  {name} {action}");
            }
            config += ")\n\n";
        }
        if !chords.is_empty() {
            let _ = write!(config, "(defchordsv2\n{chords})\n\n");
        }

        config.truncate(config.trim_end().len());
        config + "\n"
    }

    fn layer(&mut self, name: &str, board: &Board) -> String {
        let dof = self.dof;
        let is_main = name == "main";
        let mut rows = board
            .names
            .iter()
            .map(|row| {
                let keys = row.iter().map(|key| if is_main { *key } else { "_" });
                keys.map(String::from).collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        let is_nothing = |key: &Key| matches!(key, Key::Empty | Key::Transparent);
        for (y, row) in dof.layers()[name].rows().enumerate() {
            for (x, key) in row.iter().enumerate() {
                let pos = Pos::new(y, x);
                let hold = dof.hold(name, pos);

                match board.position(y, x) {
                    // An empty spot on the main layer is usually a key the layout is not about
                    _ if is_main
                        && hold.is_none()
                        && is_nothing(key)
                        && dof.shift_layer().get_key(pos).is_ok_and(is_nothing) => {}
                    // Transparent keys in kanata include the hold of the main layer
                    Some((y, x)) if key.is_transparent() && hold == dof.hold("main", pos) => {
                        rows[y][x] = "_".into();
                    }
                    Some(position) => {
                        let tap = self.tap(name, pos, key);
                        rows[position.0][position.1] = match hold {
                            Some(hold) => {
                                self.alias(format!("hold-{}-{y}-{x}", name_of(name)), |this| {
                                    let hold = this.held(hold);
                                    format!("(tap-hold $hold-time $hold-time {tap} {hold})")
                                })
                            }
                            None => tap,
                        };
                    }
                    None => self
                        .lost
                        .push(format!("the {key} key, there is no room for it")),
                }
            }
        }

        grid(&rows)
    }

    /// What a key does when it's tapped, or always if it has no hold.
    fn tap(&mut self, layer: &str, pos: Pos, key: &Key) -> String {
        let dof = self.dof;

        if layer != "main" {
            return match dof.main_layer().get_key(pos) {
                Ok(main) if key.is_transparent() => self.tap("main", pos, main),
                _ => self.action(layer, key),
            };
        }

        let action = match key {
            Key::Transparent => "XX".into(),
            key => self.action(layer, key),
        };
        let shifted = dof.shift_layer().get_key(pos).unwrap_or(key);
        if key.is_char() || shifted.is_transparent() || shifted == key {
            return action;
        }
        self.alias(format!("shift-{}-{}", pos.row(), pos.col()), |this| {
            this.with_shift(action, shifted)
        })
    }

    fn held(&mut self, hold: &Key) -> String {
        match hold {
            // Rules don't change it, so it's not part of a swap
            Key::Char(c) => self.typed(*c),
            hold => self.action("main", hold),
        }
    }

    fn chords(&mut self, layers: &[&String], board: &Board) -> String {
        let dof = self.dof;
        let mut chords = String::new();

        // The same keys can only be used once, also on different layers
        let mut seen = Vec::new();
        let mut combos = dof.combos().0.iter().collect::<Vec<_>>();
        combos.sort_by_key(|(layer, _)| *layer != "main");

        for (layer, combos) in combos {
            for (positions, output) in combos {
                let keys = positions.iter().map(|pos| board.name(pos));
                let keys = keys.collect::<Option<BTreeSet<_>>>();
                let is_possible = |keys: &BTreeSet<_>| {
                    layer != "shift"
                        && !output.is_transparent()
                        && keys.len() > 1
                        && !seen.contains(keys)
                };

                match keys.filter(is_possible) {
                    Some(keys) => {
                        let action = self.action(layer, output);
                        let others = layers.iter().filter(|other| **other != layer);
                        let others = others.map(|other| name_of(other)).collect::<Vec<_>>();
                        let _ = writeln!(
                            chords,
                            "  ({}) {action} {COMBO_TIMEOUT_MS} all-released ({})",
                            keys.iter().copied().collect::<Vec<_>>().join(" "),
                            others.join(" ")
                        );
                        seen.push(keys);
                    }
                    _ => {
                        let combo = format!("the combo for {output} on the {layer} layer");
                        self.lost.push(combo);
                    }
                }
            }
        }

        chords
    }

    fn action(&mut self, layer: &str, key: &Key) -> String {
        match key {
            Key::Empty => "XX".into(),
            Key::Transparent => "_".into(),
            Key::Char(c) if layer == "main" => self.main_char(*c),
            Key::Char(c) => self.type_char(*c),
            Key::Word(text) => self.type_text(text),
            Key::Special(special) => special_key(special).into(),
            Key::Layer { label } if label == "shift" => "lsft".into(),
            Key::Layer { label } => format!("(layer-while-held {})", name_of(label)),
            Key::Magic { label } => self.magic(label),
            Key::OneShot(one_shot) => {
                let name = match one_shot {
                    OneShot::Layer { label } => format!("one-shot-layer-{}", name_of(label)),
                    modifier => format!("one-shot-{}", modifier.held()),
                };
                self.alias(name, |this| {
                    let held = this.action(layer, &one_shot.held());
                    format!("(one-shot $one-shot-time {held})")
                })
            }
        }
    }

    fn alias(&mut self, name: String, action: impl FnOnce(&mut Self) -> String) -> String {
        if !self.aliases.iter().any(|(other, _)| *other == name) {
            let action = action(self);
            self.aliases.push((name.clone(), action));
        }
        format!("@{name}")
    }

    /// The case of a letter doesn't matter in rules, so both cases have the same marker.
    fn marker(&mut self, c: char) -> &'static str {
        let c = lowercase(c);
        let i = self.marked.iter().position(|marked| *marked == c);
        let i = i.unwrap_or_else(|| {
            if self.marked.len() < MARKERS.len() - 1 {
                self.marked.push(c);
                self.marked.len() - 1
            } else {
                MARKERS.len() - 1
            }
        });
        MARKERS[i]
    }

    /// What to press for a character, in order.
    fn keys(&mut self, c: char) -> Vec<String> {
        match us_key(c) {
            Some((key, false)) => vec![key_name(key)],
            Some((key, true)) => vec![format!("S-{key}")],
            None => vec![format!("(unicode {c})"), self.marker(c).into()],
        }
    }

    fn type_char(&mut self, c: char) -> String {
        match self.keys(c).as_slice() {
            [key] => key.clone(),
            keys => format!("(multi {})", keys.join(" ")),
        }
    }

    fn type_text(&mut self, text: &str) -> String {
        if text.is_empty() {
            return "XX".into();
        }

        // Pressing a key does nothing if the one before the word typed the same and is still down
        let used = text.chars().filter_map(us_key).map(|(key, _)| key);
        let release = used.collect::<BTreeSet<_>>().into_iter();
        let release = release.map(|key| format!("(release-key {}) ", key_name(key)));
        let release = release.collect::<String>();

        let keys = text.chars().flat_map(|c| self.keys(c));
        let keys = keys.map(in_macro).collect::<Vec<_>>().join(" ");
        format!("(multi {release}(macro {keys}))")
    }

    /// Characters on the shift layer that are typed without shift.
    fn unshifted(&self) -> impl Iterator<Item = char> {
        let main = self.dof.main_layer().keys();
        main.zip(self.dof.shift_layer().keys())
            .filter(|(key, shifted)| **shifted != key.shifted())
            .flat_map(|(_, shifted)| match shifted {
                Key::Word(text) => text.chars().collect(),
                key => Vec::from_iter(key.char_output()),
            })
            .filter(|c| *c != ' ' && matches!(us_key(*c), Some((_, false))))
    }

    /// Types a character of the main layer, or what's in its place on the shift layer.
    fn typed(&mut self, c: char) -> String {
        let key = Key::Char(c);
        let main = self.dof.main_layer().keys();
        let shifted = main
            .zip(self.dof.shift_layer().keys())
            .find(|(main, _)| **main == key)
            .map_or_else(|| key.shifted(), |(_, shifted)| shifted.clone());

        // Shift does nothing for characters that aren't on a US keyboard
        if shifted.is_transparent() || (shifted == key.shifted() && us_key(c).is_some()) {
            return self.type_char(c);
        }

        self.alias(
            format!("shift-{}", name_of(c.encode_utf8(&mut [0; 4]))),
            |this| {
                let plain = this.type_char(c);
                this.with_shift(plain, &shifted)
            },
        )
    }

    fn with_shift(&mut self, plain: String, shifted: &Key) -> String {
        let shifted = match shifted {
            Key::Empty => "XX".into(),
            Key::Word(text) => {
                let keys = text.chars().flat_map(|c| match us_key(c) {
                    Some((key, false)) if key != ' ' => {
                        vec![
                            format!("(unshift {})", key_name(key)),
                            self.marker(c).into(),
                        ]
                    }
                    _ => self.keys(c),
                });
                format!("(macro {})", keys.collect::<Vec<_>>().join(" "))
            }
            Key::Char(c) => match us_key(*c) {
                // Shift is already held
                Some((key, true)) => key.into(),
                Some((key, false)) => {
                    let marker = self.marker(*c);
                    format!("(multi (unshift {}) {marker})", key_name(key))
                }
                None => self.type_char(*c),
            },
            shifted => {
                let is_dead = |label| self.dof.dead().key(label).is_some();
                if !shifted.magic_label().is_some_and(is_dead) {
                    self.lost
                        .push(format!("the {shifted} key on the shift layer"));
                }
                return plain;
            }
        };
        format!("(fork {plain} {shifted} (lsft rsft))")
    }

    /// A check for whether this text was typed last.
    fn after(&mut self, lead: &str) -> Option<String> {
        let after = self.after_text(lead);
        if after.is_none() {
            self.lost
                .push(format!("rules after {lead}, which kanata can't check for"));
        }
        after
    }

    fn after_text(&mut self, lead: &str) -> Option<String> {
        let mut chars = lead.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            return self.after_char(c);
        }

        // Shift can have been pressed after each character, which moves the ones before it back
        let mut histories = vec![(Vec::new(), 1)];
        for c in lead.chars().rev() {
            let mut longer = Vec::new();
            for (checks, recency) in histories {
                if let Some(check) = self.typed_at(c, recency)? {
                    longer.push(([checks.clone(), vec![check]].concat(), recency + 1));
                }
                if let Some(check) = self.typed_at(c, recency + 1)? {
                    let shift = either_shift(recency);
                    longer.push(([checks, vec![shift, check]].concat(), recency + 2));
                }
            }
            histories = longer;
        }

        let histories = histories.iter();
        let histories = histories.map(|(checks, _)| format!("(and {})", checks.join(" ")));
        any(histories.collect())
    }

    /// A check for whether this character was typed last.
    fn after_char(&mut self, c: char) -> Option<String> {
        let mut checks = Vec::new();
        if let Some((key, shift)) = us_key(c) {
            let template = match shift {
                true => "after-shifted",
                false if ignores_shift(key) => "after",
                false => "after-plain",
            };
            checks.push(format!("(t! {template} {})", key_name(key)));
        }
        if self.is_invisible(c) {
            checks.push(format!("(t! after {})", self.own_marker(c)?));
        }
        any(checks)
    }

    /// A check for whether this character was typed some amount of keys ago, where 1 is the last one.
    /// The inner `None` is for when that's too long ago.
    fn typed_at(&mut self, c: char, recency: usize) -> Option<Option<String>> {
        let mut checks = Vec::new();
        if let Some((key, shift)) = us_key(c) {
            let key_history = format!("(key-history {} {recency})", key_name(key));
            let before = recency + 1;
            checks.push(match shift {
                _ if before > MAX_HISTORY => key_history,
                true => format!("(and {key_history} {})", either_shift(before)),
                false if ignores_shift(key) => key_history,
                false => format!("(and {key_history} (not {}))", either_shift(before)),
            });
        }
        if self.is_invisible(c) {
            checks.push(format!("(key-history {} {recency})", self.own_marker(c)?));
        }
        Some((recency <= MAX_HISTORY).then(|| any(checks)).flatten())
    }

    /// Whether kanata doesn't remember it, at least for some of the keys that type this character.
    fn is_invisible(&self, c: char) -> bool {
        us_key(c).is_none() || self.unshifted().any(|unshifted| unshifted == c)
    }

    /// The marker of this character, if it's not shared with others.
    fn own_marker(&mut self, c: char) -> Option<&'static str> {
        let marker = self.marker(c);
        self.marked.contains(&lowercase(c)).then_some(marker)
    }

    fn magic(&mut self, label: &str) -> String {
        let Some(magic) = self.dof.magic().key(label) else {
            return "XX".into();
        };

        self.alias(format!("magic-{}", name_of(label)), |this| {
            let mut rules = magic.rules().iter().collect::<Vec<_>>();
            rules.sort_by_key(|(lead, _)| std::cmp::Reverse(lead.chars().count()));

            let mut switch = "(switch\n".to_string();
            for (lead, output) in rules {
                let Some(after) = this.after(lead) else {
                    continue;
                };
                let mut chars = output.chars();
                let action = match (chars.next(), chars.next()) {
                    (Some(c), None) => this.typed(c),
                    _ => this.type_text(output),
                };

                // The key that typed the character can still be down, and then pressing it again
                // does nothing. Repeating does, but if shift was pressed since it repeats that.
                if lead == output
                    && let [c] = output.chars().collect::<Vec<_>>()[..]
                    && let Some((key, false)) = us_key(c)
                {
                    let key = key_name(key);
                    let check = match ignores_shift(c) {
                        true => format!("(key-history {key} 1)"),
                        false => format!("(and (key-history {key} 1) {after})"),
                    };
                    let _ = writeln!(switch, "    ({check}) rpt break");
                }
                let _ = writeln!(switch, "    ({after}) {action} break");
            }
            switch + "    () XX break)"
        })
    }

    /// A character on the main layer, which can be part of an adaptive swap.
    fn main_char(&mut self, c: char) -> String {
        let adaptive = self.dof.adaptive();
        let key = Key::Char(c);

        let mut leads = adaptive.leading().collect::<Vec<_>>();
        let swapped = |lead: &str| *adaptive.output(lead, &key) != key;
        if !leads.iter().any(|lead| swapped(lead)) {
            return self.typed(c);
        }

        // Only the rule with the longest text applies, even if this key isn't in it
        let all = leads.clone();
        leads.retain(|lead| {
            swapped(lead)
                || all
                    .iter()
                    .any(|other| lead.ends_with(other) && swapped(other))
        });
        leads.sort_by_key(|lead| std::cmp::Reverse(lead.chars().count()));

        self.alias(
            format!("swap-{}", name_of(c.encode_utf8(&mut [0; 4]))),
            |this| {
                // Nothing swaps while shift is held
                let mut switch = format!("(switch\n    (lsft rsft) {} break\n", this.typed(c));
                for lead in leads {
                    if let (Some(after), Key::Char(o)) =
                        (this.after(lead), adaptive.output(lead, &key))
                    {
                        let action = this.type_char(*o);
                        let _ = writeln!(switch, "    ({after}) {action} break");
                    }
                }
                switch + &format!("    () {} break)", this.type_char(c))
            },
        )
    }
}

fn lowercase(c: char) -> char {
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(lower), None) => lower,
        _ => c,
    }
}

/// Spaces and some symbols can't be in the name of a layer or alias.
fn name_of(text: &str) -> String {
    let name = text.chars().map(|c| match c {
        '(' | ')' | '"' | ';' | '#' | '|' | '$' | '@' => format!("u{:x}", c as u32),
        c if c.is_whitespace() || c.is_control() => format!("u{:x}", c as u32),
        c => c.into(),
    });
    name.collect()
}

/// Just a number is a delay in a macro.
fn in_macro(key: String) -> String {
    match key.parse::<u8>() {
        Ok(digit) => format!("Digit{digit}"),
        Err(_) => key,
    }
}

fn special_key(key: &SpecialKey) -> &'static str {
    match key {
        SpecialKey::Esc => "esc",
        SpecialKey::Repeat => "rpt",
        SpecialKey::Space => "spc",
        SpecialKey::Tab => "tab",
        SpecialKey::Enter => "ret",
        SpecialKey::Shift => "lsft",
        SpecialKey::Caps => "caps",
        SpecialKey::Ctrl => "lctl",
        SpecialKey::Alt => "lalt",
        SpecialKey::Meta => "lmet",
        SpecialKey::Menu => "menu",
        SpecialKey::Fn => "fn",
        SpecialKey::Backspace => "bspc",
        SpecialKey::Del => "del",
    }
}
