//! Types on exported layouts with kanata itself, and compares the output with what libdof says each
//! key types.

use dof_convert::{Export, Format, export};
use kanata_state_machine::{
    Kanata,
    oskbd::{KeyEvent, KeyValue},
    str_to_oscode,
};
use libdof::{
    Dof, Keyboard,
    dofinitions::{FormFactor, Key},
};

const PHYSICAL: [&str; 3] = [
    "tab q w e r t y u i o p",
    "caps a s d f g h j k l ; '",
    "lsft z x c v b n m , . /",
];

const SWAPS_AND_SHIFT: &str = r#"{
    "name": "Swaps and shift",
    "board": "ansi",
    "layers": {
        "main": [
            "b f &mgc p w  ' . u o y",
            "n s t d g  k r e a i ;",
            "q v c m x  l h , z j"
        ],
        "shift": [
            "B F * P W  ! ? U O Y",
            "N S T D G  K R E A I :",
            "Q V C M X  L H < Z J"
        ]
    },
    "magic": {
        "mgc": { "a": "a", "b": "'", "ab": ",", "th": "e", ".": "u", "!": "h", " ": "t", " t": "h" }
    },
    "adaptive": {
        "u": ["e o"],
        "qu": [],
        "'": ["l f"],
        "y": [", u i"]
    },
    "fingering": "angle"
}"#;

const SYMBOLS_WITHOUT_SHIFT: &str = r#"{
    "name": "Symbols without shift",
    "board": "iso",
    "layers": {
        "main": [
            "a b c &mgc ; é",
            "d e f g .",
            ", h i j k"
        ],
        "shift": [
            "A B C * , É",
            "D E F G 7",
            "- H I J K"
        ]
    },
    "magic": { "mgc": { "a": "a", "b": ";", "c": ".", " ": "h", ",": "a", "7": "é", "é": ",", "b,": "k" } },
    "adaptive": { "d": ["; e", ". , f"], "ed": ["f g"], "é": ["a b"], ".": ["i j"] },
    "fingering": ["0 1 2 3 3 6", "0 1 2 3 3", "0 1 2 3 3"]
}"#;

fn dof(json: &str) -> Dof {
    serde_json::from_str(json).unwrap()
}

fn kanata(json: &str) -> Export {
    export(&dof(json), Format::Kanata).unwrap()
}

/// Presses keys, and returns what a system set to US qwerty would type.
fn simulate(config: &str, events: &[(&str, KeyValue)]) -> String {
    let mut kanata = Kanata::new_from_str(config, Default::default()).unwrap();

    for (key, value) in events {
        let key = str_to_oscode(key).unwrap();
        kanata
            .handle_input_event(&KeyEvent::new(key, *value))
            .unwrap();
        for _ in 0..12 {
            kanata.tick_ms(1, &None).unwrap();
        }
    }

    let mut shifts = 0;
    let mut typed = String::new();
    for event in &kanata.kbd_out.outputs.events {
        match event.as_str() {
            "out:↓LShift" | "out:↓RShift" => shifts += 1,
            "out:↑LShift" | "out:↑RShift" => shifts -= 1,
            _ if event.starts_with("outU:") => typed.extend(event.chars().last()),
            _ => {
                let Some(name) = event.strip_prefix("out:↓") else {
                    continue;
                };
                let c = match name {
                    "Space" => ' ',
                    "Comma" => ',',
                    "Dot" => '.',
                    "Quote" => '\'',
                    "Slash" => '/',
                    "SColon" => ';',
                    "Minus" => '-',
                    name if name.starts_with("Kb") => name.chars().last().unwrap(),
                    name if name.len() == 1 => name.to_lowercase().chars().next().unwrap(),
                    name => panic!("unexpected output {name}"),
                };
                let key = Key::Char(c);
                let key = if shifts > 0 { key.shifted() } else { key };
                typed.extend(key.char_output());
            }
        }
    }
    typed
}

fn tap(key: &str) -> [(&str, KeyValue); 2] {
    [(key, KeyValue::Press), (key, KeyValue::Release)]
}

fn type_keys(config: &str, keys: &str) -> String {
    let events = keys.split_whitespace().flat_map(tap).collect::<Vec<_>>();
    simulate(config, &events)
}

/// What a key types after this text, and whether it only repeats the last character.
fn press(dof: &Dof, history: &str, key: &Key, shift: bool) -> (Option<char>, bool) {
    let shifted = |key: &Key| {
        let main = dof.main_layer().keys();
        main.zip(dof.shift_layer().keys())
            .find(|(main, _)| *main == key)
            .map_or_else(|| key.shifted(), |(_, shifted)| shifted.clone())
            .char_output()
    };

    match key {
        Key::Magic { label } => {
            // The case is ignored, but only letters have one
            let lower = history.to_lowercase();
            let rules = dof.magic().key(label).unwrap().rules().iter();
            let rule = rules
                .filter(|(lead, _)| lower.ends_with(*lead))
                .max_by_key(|(lead, _)| lead.len());
            let Some((lead, output)) = rule else {
                return (None, false);
            };

            let c = output.chars().next();
            let c = if shift {
                c.and_then(|c| shifted(&Key::Char(c)))
            } else {
                c
            };
            (c, lead == output)
        }
        Key::Special(_) => (Some(' '), false),
        key if shift => (shifted(key), false),
        key => (dof.adaptive().output(history, key).char_output(), false),
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

fn assert_types_the_same(json: &str, seed: u64) {
    let dof = dof(json);
    let config = kanata(json).text;

    let mut keys = Vec::new();
    let physical = match dof.form_factor() {
        FormFactor::Iso => [PHYSICAL[0], PHYSICAL[1], "lsft 102d z x c v b n m , . /"],
        _ => PHYSICAL,
    };
    for (row, names) in dof.main_layer().rows().zip(physical) {
        let names = names.split_whitespace().skip(1);
        keys.extend(names.zip(row).filter(|(_, key)| !key.is_empty()));
    }
    let space = Key::from("spc");
    keys.extend([("spc", &space); 4]);

    let mut random = Random(seed);
    let mut events = Vec::new();
    let mut expected = String::new();

    let mut starts = Vec::new();
    for _ in 0..3000 {
        starts.push((expected.chars().count(), events.len()));
        let (name, key) = keys[random.below(keys.len())];
        let (next_name, next) = keys[random.below(keys.len())];
        let shift = random.below(6) == 0;

        let (first, _) = press(&dof, &expected, key, shift);
        expected.extend(first);

        if shift {
            events.push(("lsft", KeyValue::Press));
            events.extend(tap(name));
            events.push(("lsft", KeyValue::Release));
            continue;
        }

        // Two different keys that type the same character can't overlap
        let (second, is_repeat) = press(&dof, &expected, next, false);
        if name == next_name || (first == second && !is_repeat) {
            events.extend(tap(name));
        } else {
            expected.extend(second);
            events.extend([
                (name, KeyValue::Press),
                (next_name, KeyValue::Press),
                (name, KeyValue::Release),
                (next_name, KeyValue::Release),
            ]);
        }
    }

    let typed = simulate(&config, &events);
    if typed != expected {
        let same = typed
            .chars()
            .zip(expected.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let pressed = starts.iter().rfind(|(typed, _)| *typed <= same).unwrap().1;
        let part = |s: &str| {
            s.chars()
                .skip(same.saturating_sub(8))
                .take(16)
                .collect::<String>()
        };
        panic!(
            "{} with seed {seed} is different after {same} characters\nexpected {:?}\n     got {:?}\nafter {:?}",
            dof.name(),
            part(&expected),
            part(&typed),
            &events[pressed.saturating_sub(12)..pressed + 4]
        );
    }
}

#[test]
fn random_typing() {
    for seed in 1..=4 {
        assert_types_the_same(include_str!("../../../example_dofs/opal.dof"), seed);
        assert_types_the_same(SWAPS_AND_SHIFT, seed);
        assert_types_the_same(SYMBOLS_WITHOUT_SHIFT, seed);
    }
}

#[test]
fn starts_on_the_main_layer() {
    let config = kanata(include_str!("../../../example_dofs/buggy.dof")).text;
    let layer = config.find("(deflayer").unwrap();
    assert!(config[layer..].starts_with("(deflayer main"));
}

#[test]
fn layers_and_combos() {
    let config = kanata(
        r#"{
            "name": "Layers and combos",
            "board": "ansi",
            "layers": {
                "main": ["q w e", "a s d", "z x c", "~ ~ spc @sym"],
                "sym": ["1 ! *", "* * *", "* * hello", "~ ~ * *"]
            },
            "combos": { "main": { "a s": "x" }, "sym": { "1 !": "z" } },
            "fingering": ["0 1 2", "0 1 2", "0 1 2", "4 4 5 5"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());
    let config = config.text;

    let held = |keys: &str| {
        let mut events = vec![("ralt", KeyValue::Press)];
        events.extend(keys.split_whitespace().flat_map(tap));
        events.push(("ralt", KeyValue::Release));
        simulate(&config, &events)
    };
    assert_eq!(type_keys(&config, "q w e"), "qwe");
    assert_eq!(held("q w e a"), "1!ea");

    let chord = |keys: [&'static str; 2]| {
        let press = keys.map(|key| (key, KeyValue::Press));
        [press, keys.map(|key| (key, KeyValue::Release))].concat()
    };
    assert_eq!(simulate(&config, &chord(["a", "s"])), "x");
    assert_eq!(simulate(&config, &chord(["q", "w"])), "qw");
}

#[test]
fn keys_the_layout_does_not_mention_stay() {
    let config = kanata(
        r#"{
            "name": "Thumbs",
            "board": "ansi",
            "layers": { "main": ["e", "a", "o", "~ ~ spc r"] },
            "fingering": ["0", "0", "0", "4 4 5 5"]
        }"#,
    )
    .text;

    assert!(config.contains("lctl lmet lalt spc r "), "{config}");
    assert_eq!(type_keys(&config, "q ralt p"), "erp");
}

#[test]
fn shift_works_for_words_and_accents() {
    let config = kanata(
        r#"{
            "name": "Accents",
            "board": "ansi",
            "layers": { "main": ["é ß &mgc"] },
            "magic": { "mgc": { "é": "à", "à": "é" } },
            "fingering": ["0 1 2"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());

    let mut events = vec![("lsft", KeyValue::Press)];
    events.extend(["q", "w"].into_iter().flat_map(tap));
    events.push(("lsft", KeyValue::Release));
    events.extend(["q", "w", "q", "e", "e"].into_iter().flat_map(tap));
    assert_eq!(simulate(&config.text, &events), "ÉSSéßéàé");
}

#[test]
fn shift_changes_keys_that_are_not_characters() {
    let config = kanata(
        r#"{
            "name": "Shift",
            "board": "ansi",
            "layers": { "main": ["a &mgc hi rpt"], "shift": ["A ! x *"] },
            "magic": { "mgc": { "a": "b", "ab": "ab" } },
            "fingering": ["0 1 2 3"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());

    let mut events = ["q", "w", "w", "e", "r"]
        .into_iter()
        .flat_map(tap)
        .collect::<Vec<_>>();
    events.push(("lsft", KeyValue::Press));
    events.extend(["q", "w", "e"].into_iter().flat_map(tap));
    assert_eq!(simulate(&config.text, &events), "ababhiiA!x");
}

#[test]
fn says_what_is_lost() {
    let lost = kanata(include_str!("../../../example_dofs/us_international.dof")).lost;
    assert_eq!(lost, ["the dead keys"]);

    let lost = kanata(
        r#"{
            "name": "Too much",
            "board": "colstag",
            "layers": { "main": ["&mgc à á â ã ä å æ", "ç è"] },
            "magic": { "mgc": {
                "à": "b", "á": "b", "â": "b", "ã": "b", "ä": "b", "å": "b", "æ": "b", "ç": "b",
                "è": "b", "é": "b", "abcdefghi": "i"
            } },
            "fingering": ["0 1 2 3 3 6 6 7", "0 1"]
        }"#,
    )
    .lost;
    assert_eq!(lost.len(), 3, "{lost:?}");
    assert!(lost[0].contains("shape of the board"));
    assert!(lost[1].contains("rules after abcdefghi"));
    assert!(lost[2].contains("rules after é"));
}
