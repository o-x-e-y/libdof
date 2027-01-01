//! Writes a keymap for ZMK with zmk-adaptive-key, which does something else depending on the key that
//! was sent before it. That's what magic keys, adaptive swaps and dead keys are made of.

use std::{collections::BTreeSet, fmt};

use libdof::{
    Dof, Keyboard,
    dofinitions::{Key, OneShot, SpecialKey},
    interaction::Pos,
};

use crate::{
    Export, ExportError, Options,
    board::Board,
    kanata::{grid, us_key},
};

const MODULE: &str = "\
//
// This needs https://github.com/urob/zmk-adaptive-key. In config/west.yml, add this to the remotes:
//     - name: urob
//       url-base: https://github.com/urob
// and this to the projects:
//     - name: zmk-adaptive-key
//       remote: urob
//       revision: main
// The revision of zmk has to be main as well. Keys can get stuck with v0.3 of the module.
";

const TIMES: [(&str, u32, &str); 4] = [
    (
        "HOLD_MS",
        200,
        "how long a key has to be held to do something else",
    ),
    (
        "ONE_SHOT_MS",
        1000,
        "how long a one-shot key waits for the next key",
    ),
    (
        "COMBO_MS",
        50,
        "how far apart the keys of a combo can be pressed",
    ),
    (
        "WORD_MS",
        5,
        "how long each key of a word is down, and the time in between",
    ),
];

/// ZMK has room for 64 key presses and releases by default, which is enough for two of these in a row.
const MAX_WORD: usize = 16;

const SHIFT: &str = "<(MOD_LSFT|MOD_RSFT)>";

/// Keys that don't exist on real keyboards, and that operating systems ignore.
const UNUSED_KEYS: [&str; 7] = ["INT7", "INT8", "INT9", "LANG6", "LANG7", "LANG8", "LANG9"];

pub fn export(dof: &Dof, options: &Options) -> Result<Export, ExportError> {
    let mut lost = Vec::new();
    let board = match &options.board {
        Some(text) => Board::from_devicetree(text, dof)?,
        None => {
            lost.push(
                "the order of the keys on your keyboard, without a board they're in the order of the layout"
                    .into(),
            );
            Board::of_layout(dof)
        }
    };

    let mut exporter = Exporter {
        dof,
        board,
        layers: layers(dof),
        behaviors: Vec::new(),
        key: 0,
        remembered: Vec::new(),
        untyped: BTreeSet::new(),
        long_leads: BTreeSet::new(),
        lost,
    };
    exporter.remember();
    let text = exporter.keymap();
    exporter.limits();

    Ok(Export {
        text,
        lost: exporter.lost,
    })
}

/// What a key does. Behaviors have zero, one or two parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Binding {
    behavior: String,
    parameter: Option<String>,
}

impl Binding {
    fn new(behavior: &str) -> Self {
        Self {
            behavior: behavior.into(),
            parameter: None,
        }
    }

    fn with(behavior: &str, parameter: impl fmt::Display) -> Self {
        Self {
            behavior: behavior.into(),
            parameter: Some(parameter.to_string()),
        }
    }

    fn none() -> Self {
        Self::new("none")
    }

    fn kp(key: impl fmt::Display) -> Self {
        Self::with("kp", key)
    }
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "&{}", self.behavior)?;
        match &self.parameter {
            Some(parameter) => write!(f, " {parameter}"),
            None => Ok(()),
        }
    }
}

/// The layers that can be reached from this one.
fn next_layers<'a>(dof: &'a Dof, layer: &str) -> BTreeSet<&'a str> {
    let grids = [dof.layers().get(layer), dof.holds().get(layer)];
    let keys = grids.into_iter().flatten().flat_map(|grid| grid.keys());
    let combos = dof.combos().0.get(layer).into_iter().flatten();
    let labels = keys
        .chain(combos.map(|(_, output)| output))
        .filter_map(|key| match key {
            Key::OneShot(OneShot::Layer { label }) => Some(label.as_str()),
            key => key.layer_label(),
        });
    labels.filter(|label| *label != "shift").collect()
}

/// The names of the layers without shift, in the order that ZMK needs. The highest one that is active
/// wins, so a layer comes after the ones that lead to it.
fn layers(dof: &Dof) -> Vec<&str> {
    fn visit<'a>(dof: &'a Dof, layer: &'a str, seen: &mut Vec<&'a str>, order: &mut Vec<&'a str>) {
        if seen.contains(&layer) {
            return;
        }
        seen.push(layer);

        for next in next_layers(dof, layer) {
            visit(dof, next, seen, order);
        }
        order.push(layer);
    }

    let (mut seen, mut order) = (Vec::new(), Vec::new());
    for layer in dof.layers().keys().filter(|layer| *layer != "shift") {
        visit(dof, layer, &mut seen, &mut order);
    }
    order.retain(|layer| *layer != "main");
    order.push("main");
    order.reverse();
    order
}

fn key_name(key: char) -> String {
    let name = match key {
        ' ' => "SPACE",
        '\n' => "RET",
        '\t' => "TAB",
        '-' => "MINUS",
        '=' => "EQUAL",
        '[' => "LBKT",
        ']' => "RBKT",
        '\\' => "BSLH",
        ';' => "SEMI",
        '\'' => "SQT",
        '`' => "GRAVE",
        ',' => "COMMA",
        '.' => "DOT",
        '/' => "FSLH",
        digit if digit.is_ascii_digit() => return format!("N{digit}"),
        letter => return letter.to_uppercase().to_string(),
    };
    name.into()
}

/// The keycode for a character, on a system that is set to US qwerty.
fn keycode(c: char) -> Option<String> {
    let (key, shift) = us_key(c)?;
    let name = key_name(key);
    Some(if shift { format!("LS({name})") } else { name })
}

/// Part of the name of a behavior, which can't have symbols.
fn name_of(c: char) -> String {
    match us_key(c) {
        Some((key, false)) => key_name(key).to_lowercase(),
        Some((key, true)) => format!("shift_{}", key_name(key).to_lowercase()),
        None => format!("u{:x}", c as u32),
    }
}

fn special_key(key: &SpecialKey) -> Binding {
    Binding::kp(match key {
        SpecialKey::Repeat => return Binding::new("key_repeat"),
        SpecialKey::Esc => "ESC",
        SpecialKey::Space => "SPACE",
        SpecialKey::Tab => "TAB",
        SpecialKey::Enter => "RET",
        SpecialKey::Shift => "LSHFT",
        SpecialKey::Caps => "CAPS",
        SpecialKey::Ctrl => "LCTRL",
        SpecialKey::Alt => "LALT",
        SpecialKey::Meta => "LGUI",
        SpecialKey::Menu => "K_APP",
        SpecialKey::Fn => "GLOBE",
        SpecialKey::Backspace => "BSPC",
        SpecialKey::Del => "DEL",
    })
}

/// The case of a letter doesn't matter in rules, but symbols are different characters with shift.
fn ignores_shift(c: char) -> bool {
    c.is_alphabetic() || c == ' '
}

fn single(text: &str) -> Option<char> {
    let mut chars = text.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn adaptive_key(default: &Binding, rules: &[(String, Binding)]) -> String {
    let mut body = format!(
        "compatible = \"zmk,behavior-adaptive-key\";\n#binding-cells = <0>;\nbindings = <{default}>;\n"
    );
    for (i, (trigger, output)) in rules.iter().enumerate() {
        body += &format!("rule_{i} {{ {trigger} bindings = <{output}>; }};\n");
    }
    body
}

fn mod_morph(plain: &Binding, shifted: &Binding, keep_shift: bool) -> String {
    let keep = match keep_shift {
        true => format!("keep-mods = {SHIFT};\n"),
        false => String::new(),
    };
    format!(
        "compatible = \"zmk,behavior-mod-morph\";\n#binding-cells = <0>;\nbindings = <{plain}>, <{shifted}>;\nmods = {SHIFT};\n{keep}"
    )
}

/// Something that ZMK can't remember by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Remembered {
    Dead(String),
    /// ZMK remembers a symbol that is typed without shift as if shift was used, if shift is held.
    WithoutShift(char),
}

struct Behavior {
    name: String,
    body: String,
    /// The only key that can use it, because it only remembers what it did for one key. Two magic keys
    /// that share one get stuck if they're pressed at the same time.
    key: Option<usize>,
}

struct Exporter<'a> {
    dof: &'a Dof,
    board: Board,
    layers: Vec<&'a str>,
    behaviors: Vec<Behavior>,
    /// The key or combo that behaviors are for at the moment.
    key: usize,
    /// These have one of the [`UNUSED_KEYS`].
    remembered: Vec<Remembered>,
    untyped: BTreeSet<char>,
    long_leads: BTreeSet<String>,
    lost: Vec<String>,
}

impl Exporter<'_> {
    fn remember(&mut self) {
        let dof = self.dof;
        let magic = dof.magic().keys().values().flat_map(|key| key.leading());
        let leads = magic.chain(dof.adaptive().leading()).filter_map(single);
        let leads = leads.collect::<Vec<_>>();
        let matters = |c: char| {
            let shifted = Key::Char(c).shifted().char_output();
            leads.contains(&c) || shifted.is_some_and(|c| leads.contains(&c))
        };

        let without_shift = dof
            .shift_layer()
            .keys()
            .filter_map(Key::char_output)
            .filter(|c| !ignores_shift(*c) && matches!(us_key(*c), Some((_, false))))
            .filter(|c| matters(*c))
            .collect::<BTreeSet<_>>();

        let dead = dof
            .dead()
            .labels()
            .map(|label| Remembered::Dead(label.into()));
        let mut remembered = dead.collect::<Vec<_>>();
        remembered.extend(without_shift.into_iter().map(Remembered::WithoutShift));

        for lost in remembered.drain(UNUSED_KEYS.len().min(remembered.len())..) {
            self.lost.push(match lost {
                Remembered::Dead(label) => format!("the dead key {label}, there are too many"),
                Remembered::WithoutShift(c) => {
                    format!("rules after {c} when it's typed with shift, there are too many")
                }
            });
        }
        self.remembered = remembered;
    }

    fn unused_key(&self, remembered: &Remembered) -> Option<&'static str> {
        let i = self
            .remembered
            .iter()
            .position(|other| other == remembered)?;
        Some(UNUSED_KEYS[i])
    }

    fn keymap(&mut self) -> String {
        let layers = self.layers.clone();
        let layers = layers.iter().map(|name| {
            let label = match *name {
                "main" => "main".into(),
                name => format!("layer_{}", self.layer_index(name).unwrap_or_default()),
            };
            let display_name = name.replace(['"', '\\', '\n', '\r'], "");
            let keys = indent(&self.layer(name), 3);
            format!(
                "        {label} {{\n            display-name = \"{display_name}\";\n            bindings = <\n{keys}            >;\n        }};\n"
            )
        });
        let layers = layers.collect::<Vec<_>>().join("\n");
        let combos = self.combos();

        if !self.remembered.is_empty() {
            let keys = &UNUSED_KEYS[..self.remembered.len()];
            // With shift they're different keys
            let keys = keys.iter().map(|key| format!("{key} LS({key}) RS({key})"));
            let keys = keys.collect::<Vec<_>>().join(" ");
            let body = adaptive_key(&Binding::none(), &[]) + &format!("dead-keys = <{keys}>;\n");
            self.shared_behavior("only_remembered", body);
        }

        let mut behaviors = String::new();
        for Behavior { name, body, .. } in &self.behaviors {
            behaviors += &format!(
                "        {name}: {name} {{\n{}        }};\n\n",
                indent(body, 3)
            );
        }
        behaviors.truncate(behaviors.trim_end().len());

        let mut nodes = Vec::new();
        if !behaviors.is_empty() {
            nodes.push(format!("    behaviors {{\n{behaviors}\n    }};\n"));
        }
        if !combos.is_empty() {
            nodes.push(format!(
                "    combos {{\n        compatible = \"zmk,combos\";\n\n{combos}    }};\n"
            ));
        }
        nodes.push(format!(
            "    keymap {{\n        compatible = \"zmk,keymap\";\n\n{layers}    }};\n"
        ));

        let nodes = format!("/ {{\n{}}};\n", nodes.join("\n"));
        let mut one_shots = String::new();
        for (name, extra) in [("sk", "    quick-release;\n"), ("sl", "")] {
            if nodes.contains(&format!("&{name} ")) || nodes.contains(&format!("&{name}>")) {
                one_shots +=
                    &format!("&{name} {{\n    release-after-ms = <ONE_SHOT_MS>;\n{extra}}};\n\n");
            }
        }
        let body = one_shots + &nodes;

        let name = self.dof.name().replace(['\n', '\r', '\\'], " ");
        let module = match body.contains("zmk,behavior-adaptive-key") {
            true => MODULE,
            false => "",
        };
        let chosen = self.board.label.as_ref().map_or_else(String::new, |label| {
            format!(
                "//\n// The keys are in the order of {label}. If the keyboard has more than one physical layout,\n// add this to the end of the file:\n//     / {{ chosen {{ zmk,physical-layout = &{label}; }}; }};\n"
            )
        });
        let times = TIMES.iter().filter(|(name, ..)| body.contains(name));
        let times =
            times.map(|(name, ms, what)| format!("// In ms, {what}\n#define {name} {ms}\n"));
        let mut times = times.collect::<String>();
        if !times.is_empty() {
            times.push('\n');
        }

        format!(
            "// {name}\n// For a system that is set to US qwerty.\n{module}{chosen}\n#include <behaviors.dtsi>\n#include <dt-bindings/zmk/keys.h>\n#include <dt-bindings/zmk/modifiers.h>\n\n{times}{body}"
        )
    }

    fn layer(&mut self, name: &str) -> String {
        let dof = self.dof;
        let is_main = name == "main";
        let missing = if is_main {
            Binding::none()
        } else {
            Binding::new("trans")
        };
        let mut keys = vec![missing.to_string(); self.board.len()];
        let mut unused = (0..keys.len()).collect::<BTreeSet<_>>();

        for (y, row) in dof.layers()[name].rows().enumerate() {
            for (x, key) in row.iter().enumerate() {
                let pos = Pos::new(y, x);
                let hold = dof.hold(name, pos);

                let Some(position) = self.board.position(pos) else {
                    if hold.is_some() || !matches!(key, Key::Empty | Key::Transparent) {
                        let on_layer = if is_main {
                            String::new()
                        } else {
                            format!(" on {name}")
                        };
                        self.lost
                            .push(format!("the {key} key{on_layer}, there is no room for it"));
                    }
                    continue;
                };
                unused.remove(&position);
                if is_main && self.board.moved.contains(&pos) {
                    self.lost.push(format!(
                        "the place of the {key} key, it had to go to another column"
                    ));
                }

                // Transparent keys include the hold of the main layer
                if !is_main && key.is_transparent() && hold == dof.hold("main", pos) {
                    continue;
                }
                self.key = position;
                let tap = self.tap(name, pos, key);
                let binding = match hold {
                    Some(hold) => {
                        let hold = self.held(hold);
                        self.hold_tap(hold, tap)
                    }
                    None => tap,
                };
                keys[position] = binding.to_string();
            }
        }

        if is_main && !unused.is_empty() {
            self.lost.push(format!(
                "{} of the {} keys on the keyboard aren't on the layout, so they do nothing",
                unused.len(),
                keys.len()
            ));
        }

        let rows = self.board.rows.iter().map(|row| keys[row.clone()].to_vec());
        grid(&rows.collect::<Vec<_>>())
    }

    /// What a key does when it's tapped, or always if it has no hold.
    fn tap(&mut self, layer: &str, pos: Pos, key: &Key) -> Binding {
        let dof = self.dof;

        if layer != "main" {
            return match dof.main_layer().get_key(pos) {
                Ok(main) if key.is_transparent() => self.tap("main", pos, main),
                _ => self.action(layer, key),
            };
        }

        let action = match key {
            Key::Transparent => return Binding::none(),
            key => self.action(layer, key),
        };
        let shifted = dof.shift_layer().get_key(pos).unwrap_or(key);
        if key.is_char() || shifted.is_transparent() || shifted == key {
            return action;
        }
        let name = format!("shift_{}_{}", pos.row(), pos.col());
        self.with_shift(&name, &action, shifted)
    }

    fn held(&mut self, hold: &Key) -> Binding {
        match hold {
            // Rules don't change it, so it's not part of a swap
            Key::Char(c) => self.typed("hold", *c),
            hold => self.action("main", hold),
        }
    }

    fn hold_tap(&mut self, hold: Binding, tap: Binding) -> Binding {
        let body = format!(
            "compatible = \"zmk,behavior-hold-tap\";\n#binding-cells = <2>;\nflavor = \"tap-preferred\";\ntapping-term-ms = <HOLD_MS>;\nbindings = <&{}>, <&{}>;\n",
            hold.behavior, tap.behavior
        );
        let name = format!("hold_{}_{}", hold.behavior, tap.behavior);
        let behavior = self.shared_behavior(&name, body).behavior;
        let parameter = |binding: Binding| binding.parameter.unwrap_or_else(|| "0".into());
        Binding::with(&behavior, format!("{} {}", parameter(hold), parameter(tap)))
    }

    fn action(&mut self, layer: &str, key: &Key) -> Binding {
        match key {
            Key::Empty => Binding::none(),
            Key::Transparent => Binding::new("trans"),
            Key::Char(c) if layer == "main" => self.main_char(*c),
            Key::Char(c) => self.type_char(*c),
            Key::Word(text) => self.type_text(text),
            Key::Special(SpecialKey::Space) if layer == "main" => {
                let rules = self.dead_rules(key);
                self.adaptive("space", Binding::kp("SPACE"), rules)
            }
            Key::Special(special) => special_key(special),
            Key::Layer { label } if label == "shift" => Binding::kp("LSHFT"),
            Key::Layer { label } => self.layer_key("mo", label),
            Key::Magic { label } if self.dof.dead().key(label).is_some() => self.dead(label),
            Key::Magic { label } => self.magic(label),
            Key::OneShot(OneShot::Layer { label }) if label != "shift" => {
                self.layer_key("sl", label)
            }
            Key::OneShot(one_shot) => {
                let held = self.action(layer, &one_shot.held());
                Binding {
                    behavior: "sk".into(),
                    ..held
                }
            }
        }
    }

    fn layer_index(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|layer| *layer == name)
    }

    fn layer_key(&self, behavior: &str, label: &str) -> Binding {
        let index = self.layer_index(label);
        index.map_or_else(Binding::none, |index| Binding::with(behavior, index))
    }

    /// Defines a behavior for this key.
    fn behavior(&mut self, name: &str, body: String) -> Binding {
        self.define(name, body, Some(self.key))
    }

    /// Defines a behavior that more than one key can use at the same time.
    fn shared_behavior(&mut self, name: &str, body: String) -> Binding {
        self.define(name, body, None)
    }

    /// Defines a behavior, or finds the one that does the same.
    fn define(&mut self, name: &str, body: String, key: Option<usize>) -> Binding {
        let name = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            // Devicetree allows 31 characters, and a number can come after it
            .take(28)
            .collect::<String>();

        let numbers = (2..).map(|i| format!("{name}_{i}"));
        for name in std::iter::once(name.clone()).chain(numbers) {
            let binding = Binding::new(&name);
            match self.behaviors.iter().find(|other| other.name == name) {
                Some(other) if other.body != body || other.key != key => continue,
                Some(_) => {}
                None => self.behaviors.push(Behavior { name, body, key }),
            }
            return binding;
        }
        unreachable!("there is always a next number")
    }

    fn adaptive(&mut self, name: &str, default: Binding, rules: Vec<(String, Binding)>) -> Binding {
        match rules.is_empty() {
            true => default,
            false => self.behavior(name, adaptive_key(&default, &rules)),
        }
    }

    fn type_char(&mut self, c: char) -> Binding {
        match keycode(c) {
            Some(key) => Binding::kp(key),
            None => {
                self.untyped.insert(c);
                Binding::none()
            }
        }
    }

    fn type_text(&mut self, text: &str) -> Binding {
        let keys = text.chars().map(|c| self.type_char(c)).collect::<Vec<_>>();
        if keys.is_empty() || keys.contains(&Binding::none()) {
            return Binding::none();
        }
        if keys.len() > MAX_WORD {
            self.lost.push(format!(
                "the text {text}, it's more than {MAX_WORD} characters"
            ));
            return Binding::none();
        }

        let keys = keys.iter().map(Binding::to_string).collect::<Vec<_>>();
        self.shared_behavior(
            &format!("word_{text}"),
            format!(
                "compatible = \"zmk,behavior-macro\";\n#binding-cells = <0>;\nwait-ms = <WORD_MS>;\ntap-ms = <WORD_MS>;\nbindings = <{}>;\n",
                keys.join(" ")
            ),
        )
    }

    /// What is in the place of a character of the main layer on the shift layer, if that's something
    /// else than usual.
    fn own_shift(&self, c: char) -> Option<&Key> {
        let key = Key::Char(c);
        let mut keys = self
            .dof
            .main_layer()
            .keys()
            .zip(self.dof.shift_layer().keys());
        let (_, shifted) = keys.find(|(main, _)| **main == key)?;
        (!shifted.is_transparent() && *shifted != key.shifted()).then_some(shifted)
    }

    /// Types a character of the main layer, or what's in its place on the shift layer.
    fn typed(&mut self, name: &str, c: char) -> Binding {
        let plain = self.type_char(c);
        match self.own_shift(c).cloned() {
            Some(shifted) => self.with_shift(&format!("{name}_{}", name_of(c)), &plain, &shifted),
            None => plain,
        }
    }

    fn with_shift(&mut self, name: &str, plain: &Binding, shifted: &Key) -> Binding {
        let output = match shifted {
            Key::Char(c) => {
                let key = self.type_char(*c);
                match self.unused_key(&Remembered::WithoutShift(*c)) {
                    Some(unused) => self.behavior(
                        &format!("remember_{name}"),
                        format!(
                            "compatible = \"zmk,behavior-macro\";\n#binding-cells = <0>;\nwait-ms = <0>;\ntap-ms = <0>;\nbindings = <&macro_press {key} &kp {unused}>, <&macro_pause_for_release>, <&macro_release &kp {unused} {key}>;\n"
                        ),
                    ),
                    None => key,
                }
            }
            shifted => self.action("shift", shifted),
        };
        // Everything that a magic key types is a capital
        let is_magic = shifted
            .magic_label()
            .is_some_and(|label| self.dof.magic().key(label).is_some());
        self.behavior(name, mod_morph(plain, &output, is_magic))
    }

    /// When this character was typed last. There can be more than one key to look for.
    fn after(&mut self, lead: &str) -> Vec<String> {
        let Some(c) = single(lead) else {
            self.long_leads.insert(lead.into());
            return Vec::new();
        };

        let mut triggers = Vec::new();
        match us_key(c) {
            Some((key, false)) => {
                let strict = if ignores_shift(key) {
                    ""
                } else {
                    " strict-modifiers;"
                };
                triggers.push(format!("trigger-keys = <{}>;{strict}", key_name(key)));
            }
            Some((key, true)) => {
                let key = key_name(key);
                triggers.push(format!("trigger-keys = <LS({key}) RS({key})>;"));
            }
            None => {
                self.untyped.insert(c);
            }
        }
        triggers.extend(self.after_unused(&Remembered::WithoutShift(c)));
        triggers
    }

    fn after_unused(&self, remembered: &Remembered) -> Option<String> {
        let key = self.unused_key(remembered)?;
        Some(format!("trigger-keys = <{key}>;"))
    }

    fn magic(&mut self, label: &str) -> Binding {
        let Some(magic) = self.dof.magic().key(label) else {
            return Binding::none();
        };

        let name = format!("magic_{label}");
        let mut rules = Vec::new();
        for (lead, output) in magic.rules() {
            let output = match single(output) {
                // This could be the same magic key again, and that never ends
                Some(c) if self.own_shift(c).is_some_and(Key::is_magic) => self.type_char(c),
                Some(c) => self.typed(&name, c),
                None => self.type_text(output),
            };
            let after = self.after(lead);
            if output != Binding::none() {
                rules.extend(after.into_iter().map(|trigger| (trigger, output.clone())));
            }
        }
        self.adaptive(&name, Binding::none(), rules)
    }

    fn dead(&self, label: &str) -> Binding {
        let key = self.unused_key(&Remembered::Dead(label.into()));
        key.map_or_else(Binding::none, Binding::kp)
    }

    /// What this key does after each of the dead keys.
    fn dead_rules(&mut self, key: &Key) -> Vec<(String, Binding)> {
        let mut rules = Vec::new();
        for (label, dead) in self.dof.dead().keys() {
            let Some(trigger) = self.after_unused(&Remembered::Dead(label.clone())) else {
                continue;
            };
            if let Some(output) = dead.rules().get(key) {
                let output = self.action("dead", output);
                if output != Binding::none() {
                    rules.push((trigger, output));
                }
            }
        }
        rules
    }

    /// A character on the main layer, which can be part of an adaptive swap.
    fn main_char(&mut self, c: char) -> Binding {
        let adaptive = self.dof.adaptive();
        let key = Key::Char(c);

        let mut rules = Vec::new();
        for lead in adaptive.leading() {
            if let Key::Char(output) = adaptive.output(lead, &key)
                && *output != c
            {
                let output = self.type_char(*output);
                let after = self.after(lead);
                if output != Binding::none() {
                    rules.extend(after.into_iter().map(|trigger| (trigger, output.clone())));
                }
            }
        }
        rules.extend(self.dead_rules(&key));

        if rules.is_empty() {
            return self.typed("key", c);
        }

        // Nothing swaps while shift is held
        let plain = self.type_char(c);
        let name = name_of(c);
        let adaptive = self.adaptive(&format!("rules_{name}"), plain.clone(), rules);
        let name = format!("key_{name}");
        match self.own_shift(c).cloned() {
            Some(shifted) => self.with_shift(&name, &adaptive, &shifted),
            None => self.behavior(&name, mod_morph(&adaptive, &plain, true)),
        }
    }

    fn combos(&mut self) -> String {
        let dof = self.dof;
        let mut combos = Vec::new();

        for (layer, on_layer) in &dof.combos().0 {
            for (keys, output) in on_layer {
                let positions = keys.iter().map(|pos| self.board.position(*pos));
                let positions = positions.map(|position| Some(position?.to_string()));
                let positions = positions.collect::<Option<Vec<_>>>();

                let (Some(positions), Some(index)) = (positions, self.layer_index(layer)) else {
                    let combo = format!("the combo for {output} on the {layer} layer");
                    self.lost.push(combo);
                    continue;
                };
                self.key = self.board.len() + combos.len();
                let action = self.action(layer, output);
                combos.push(format!(
                    "        combo_{} {{\n            timeout-ms = <COMBO_MS>;\n            key-positions = <{}>;\n            layers = <{index}>;\n            bindings = <{action}>;\n        }};\n",
                    combos.len(),
                    positions.join(" ")
                ));
            }
        }

        combos.join("\n")
    }

    /// Adds what can't be done with ZMK and the module.
    fn limits(&mut self) {
        let dof = self.dof;
        let quoted = |lead: &String| format!("'{lead}'");

        for (i, layer) in self.layers.iter().enumerate() {
            for next in next_layers(dof, layer) {
                if self.layer_index(next).is_some_and(|index| index < i) {
                    self.lost.push(format!(
                        "going from the {layer} layer to {next}, because ZMK can only go in one direction between them"
                    ));
                }
            }
        }
        if !self.untyped.is_empty() {
            let untyped = self.untyped.iter().map(char::to_string).collect::<Vec<_>>();
            self.lost.push(format!(
                "these characters, which aren't on a US keyboard: {}",
                untyped.join(" ")
            ));
        }
        if !self.long_leads.is_empty() {
            let leads = self.long_leads.iter().map(quoted).collect::<Vec<_>>();
            self.lost.push(format!(
                "rules after more than one character, because only the last key is remembered: {}",
                leads.join(" ")
            ));
        }

        let has = |is_kind: &dyn Fn(&Key) -> bool| {
            let mut layers = self
                .layers
                .iter()
                .filter_map(|name| dof.layers().get(*name));
            layers.any(|layer| layer.keys().any(is_kind))
        };
        let is_dead = |key: &Key| {
            let label = key.magic_label();
            label.is_some_and(|label| dof.dead().key(label).is_some())
        };
        if has(&|key| key.is_magic() && !is_dead(key)) {
            self.lost.push(
                "a magic key right after pressing shift does nothing, because shift is the last key then"
                    .into(),
            );
        }
        if has(&|key| *key == Key::Special(SpecialKey::Repeat)) {
            self.lost.push(
                "a repeat key right after pressing shift, or after a symbol that's only on the shift layer without needing shift"
                    .into(),
            );
        }
        let mut dead = dof
            .dead()
            .keys()
            .values()
            .flat_map(|key| key.rules().keys());
        if dead.any(Key::is_char) {
            self.lost
                .push("pressing shift after a dead key, which cancels it".into());
        }
    }
}

fn indent(text: &str, depth: usize) -> String {
    let lines = text.lines().map(|line| {
        let spaces = "    ".repeat(depth);
        format!("{spaces}{}\n", line.trim_start())
    });
    lines.collect()
}
