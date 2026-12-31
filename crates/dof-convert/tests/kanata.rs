//! Types on exported layouts with kanata itself, and compares the output with what libdof says each
//! key types.

mod common;

use common::{Random, press};
use dof_convert::{Export, Format, Options, export};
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
    export(&dof(json), Format::Kanata, &Options::default()).unwrap()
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

    let (mut left_shift, mut right_shift) = (false, false);
    let mut typed = String::new();
    for event in &kanata.kbd_out.outputs.events {
        match event.as_str() {
            "out:↓LShift" => left_shift = true,
            "out:↓RShift" => right_shift = true,
            "out:↑LShift" => left_shift = false,
            "out:↑RShift" => right_shift = false,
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
                    "Enter" => '\n',
                    "Tab" => '\t',
                    name if name.starts_with("Kb") => name.chars().last().unwrap(),
                    name if name.len() == 1 => name.to_lowercase().chars().next().unwrap(),
                    name => panic!("unexpected output {name}"),
                };
                let key = Key::Char(c);
                let key = if left_shift || right_shift {
                    key.shifted()
                } else {
                    key
                };
                typed.extend(key.char_output());
            }
        }
    }
    typed
}

fn tap(key: &str) -> [(&str, KeyValue); 2] {
    [(key, KeyValue::Press), (key, KeyValue::Release)]
}

/// Holds a key for long enough to do what's on its hold.
fn hold(key: &str) -> Vec<(&str, KeyValue)> {
    let mut events = vec![(key, KeyValue::Press)];
    events.extend([(key, KeyValue::Repeat); 20]);
    events
}

fn type_keys(config: &str, keys: &str) -> String {
    let events = keys.split_whitespace().flat_map(tap).collect::<Vec<_>>();
    simulate(config, &events)
}

/// How to type capitals.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Shift {
    Key,
    Hold(&'static str),
    OneShot(&'static str),
}

fn assert_types_the_same(json: &str, shift_with: Shift, seed: u64) {
    let dof = dof(json);
    // Otherwise holding a key right after tapping it repeats the tap
    let config = kanata(json)
        .text
        .replace("(tap-hold $hold-time", "(tap-hold 0");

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
        let shift = random.below(6) == 0 && shift_with != Shift::Hold(name);

        let (first, _) = press(&dof, &expected, key, shift);
        expected.extend(first);

        match shift_with {
            Shift::Key | Shift::Hold(_) if shift => {
                let (key, press) = match shift_with {
                    Shift::Hold(key) => (key, hold(key)),
                    _ => ("lsft", vec![("lsft", KeyValue::Press)]),
                };
                events.extend(press);
                events.extend(tap(name));
                events.push((key, KeyValue::Release));
                continue;
            }
            // Only applies to the first of the two keys
            Shift::OneShot(key) if shift => events.extend(tap(key)),
            _ => {}
        }

        // Two different keys that type the same character can't overlap
        let (second, is_repeat) = press(&dof, &expected, next, false);
        let key = |c: Option<char>| c.map(Key::Char);
        let is_same = first == second || key(first) == key(second).map(|key| key.shifted());
        if name == next_name || (is_same && !is_repeat) {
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
            "{} with {shift_with:?} and seed {seed} is different after {same} characters\nexpected {:?}\n     got {:?}\nafter {:?}",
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
        assert_types_the_same(
            include_str!("../../../example_dofs/opal.dof"),
            Shift::Key,
            seed,
        );
        assert_types_the_same(SWAPS_AND_SHIFT, Shift::Key, seed);
        assert_types_the_same(SYMBOLS_WITHOUT_SHIFT, Shift::Key, seed);
    }
}

#[test]
fn random_typing_with_holds() {
    let home_row_mods = include_str!("../../../example_dofs/home_row_mods.dof");
    let mut own_shift_layer: serde_json::Value = serde_json::from_str(SWAPS_AND_SHIFT).unwrap();
    let layers = own_shift_layer["layers"].as_object_mut().unwrap();
    for (layer, row) in [("main", "~ ~ spc !sft"), ("shift", "~ ~ * *")] {
        layers[layer].as_array_mut().unwrap().push(row.into());
    }
    own_shift_layer["fingering"] = "traditional".into();
    own_shift_layer["hold"] = serde_json::json!({ "main": [
        "~ ~ ~ ~ ~  ~ ~ ~ ~ ~",
        "mt alt ctl sft ~  ~ sft ctl alt mt ~",
        "sft ~ ~ ~ ~  ~ ~ é ~ ~",
        "~ ~ ~ ~"
    ] });
    let own_shift_layer = own_shift_layer.to_string();

    for seed in 1..=2 {
        for layout in [home_row_mods, &own_shift_layer] {
            for shift in [Shift::Key, Shift::Hold("f"), Shift::OneShot("ralt")] {
                assert_types_the_same(layout, shift, seed);
            }
        }
    }
}

#[test]
fn holds_and_one_shot_keys() {
    let config = kanata(
        r#"{
            "name": "Holds",
            "board": "ansi",
            "layers": {
                "main": ["a b &mgc é", "~ !sft d !@num"],
                "num": ["1 * * 4", "* * * *"]
            },
            "hold": {
                "main": ["x ~ y sft", "sft @num ß @num"],
                "num": ["~ z ~ ~", "* * * ~"]
            },
            "magic": { "mgc": { "x": "b", "a": "d" } },
            "combos": { "main": { "a b": "c" } },
            "fingering": ["0 1 2 3", "0 1 2 3"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());

    let type_all =
        |events: &[&[(&'static str, KeyValue)]]| simulate(&config.text, &events.concat());
    let up = |key| [(key, KeyValue::Release)];

    // Rules apply after a tap and after a character on a hold
    assert_eq!(type_all(&[&tap("q"), &tap("e")]), "ad");
    let held = type_all(&[&hold("q"), &up("q"), &tap("e")]);
    assert!(held.trim_start_matches('x') == "b", "{held}");
    assert!(type_all(&[&hold("d"), &up("d")]).starts_with('ß'));

    // Different keys with a shift on their hold, one of which does nothing when tapped
    assert_eq!(type_all(&[&hold("r"), &tap("q"), &up("r")]), "A");
    assert_eq!(type_all(&[&hold("a"), &tap("r"), &up("a")]), "É");
    assert_eq!(type_all(&[&tap("a"), &tap("q")]), "a");

    // One-shot shift and layer, which also work while they're held or have another hold
    assert_eq!(type_all(&[&tap("s"), &tap("q"), &tap("q")]), "Aa");
    assert_eq!(type_all(&[&tap("f"), &tap("q"), &tap("q")]), "1a");
    assert_eq!(
        type_all(&[&hold("s"), &tap("q"), &tap("r"), &up("s"), &tap("q")]),
        "14a"
    );
    assert_eq!(type_all(&[&tap("s"), &tap("r")]), "É");

    // A transparent key with a hold of its own
    assert_eq!(type_all(&[&hold("s"), &tap("w"), &up("s")]), "b");
    let held = type_all(&[&hold("s"), &hold("w"), &up("w"), &up("s")]);
    assert!(held.starts_with('z'), "{held}");

    // A combo with a key that has a hold
    let press = |key| [(key, KeyValue::Press)];
    let chord = [press("q"), press("w"), up("q"), up("w")].concat();
    assert_eq!(type_all(&[&chord]), "c");
    assert_eq!(type_all(&[&tap("q"), &tap("w")]), "ab");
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
fn says_which_combos_are_lost() {
    let config = kanata(
        r#"{
            "name": "Combos",
            "board": "ansi",
            "layers": { "abc": ["1 2 3"], "main": ["a b c"] },
            "combos": {
                "abc": { "1 2": "4", "2 3": "5" },
                "main": { "a b": "x", "b a": "y", "a": "z", "a a": "z", "a c": "*" }
            },
            "fingering": ["0 1 2"]
        }"#,
    );
    assert_eq!(
        config.lost,
        [
            "the combo for z on the main layer",
            "the combo for z on the main layer",
            "the combo for * on the main layer",
            "the combo for y on the main layer",
            "the combo for 4 on the abc layer",
        ]
    );
    let chord = ["q", "w"].map(|key| (key, KeyValue::Press));
    assert_eq!(simulate(&config.text, &chord), "x");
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
fn numbers_in_words() {
    let config = kanata(
        r#"{
            "name": "Numbers",
            "board": "ansi",
            "layers": { "main": ["a &mgc 2nd v12"] },
            "magic": { "mgc": { "a": "0b1" } },
            "fingering": ["0 1 2 3"]
        }"#,
    );
    assert_eq!(type_keys(&config.text, "q w e r"), "a0b12ndv12");
}

#[test]
fn labels_with_symbols() {
    let labels = [
        "*", "!", "m-1", "m1", "a(", "b)", "c\"", "d;", "$e", "#|", "@g", "'", "é",
    ];
    for [first, second] in labels.map(|label| [label, "other"]).into_iter().chain([
        ["*", "!"],
        ["m-1", "m1"],
        ["a(", "a)"],
    ]) {
        let json = serde_json::json!({
            "name": "Labels",
            "board": "ansi",
            "layers": {
                "main": [format!("a &{first} &{second} @{first} !@{second}")],
                first: ["1 * * * *"],
                second: ["2 * * * *"],
                "my layer": ["3 * * * *"]
            },
            "magic": { first: { "a": "x" }, second: { "a": "y" } },
            "fingering": ["0 1 2 3 4"]
        });
        let config = kanata(&json.to_string());
        assert_eq!(config.lost, Vec::<String>::new());

        assert_eq!(
            type_keys(&config.text, "q w q e"),
            "axay",
            "{first} {second}"
        );
        let mut events = vec![("r", KeyValue::Press)];
        events.extend(tap("q"));
        events.push(("r", KeyValue::Release));
        events.extend(["t", "q", "q"].into_iter().flat_map(tap));
        assert_eq!(simulate(&config.text, &events), "12a", "{first} {second}");
    }
}

#[test]
fn rules_with_enter_tab_and_nothing() {
    let config = kanata(
        r#"{
            "name": "Whitespace",
            "board": "ansi",
            "layers": { "main": ["a b c d &mgc ret"] },
            "magic": { "mgc": { "a": "\n", "b": "\tx\n", "c": "", "d": " y", "\n": "z" } },
            "fingering": ["0 1 2 3 4 5"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());
    assert_eq!(
        type_keys(&config.text, "q t w t e t r t y t"),
        "a\nb\tx\ncd y\nz"
    );
}

#[test]
fn words_on_the_shift_layer() {
    let config = kanata(
        r#"{
            "name": "Shift",
            "board": "ansi",
            "layers": { "main": ["a qu &mgc ~ spc"], "shift": ["A Qu, * ! x"] },
            "magic": { "mgc": { "u": "e", ",": "a", "!": "a", "x": "e" } },
            "fingering": ["0 1 2 3 4"]
        }"#,
    );
    assert_eq!(config.lost, Vec::<String>::new());

    let shifted = |key| {
        let press = vec![("lsft", KeyValue::Press)];
        [press, tap(key).to_vec(), vec![("lsft", KeyValue::Release)]].concat()
    };
    for (key, expected) in [("w", "Qu,a"), ("r", "!a"), ("t", "xe")] {
        let events = [shifted(key), tap("e").to_vec()].concat();
        assert_eq!(simulate(&config.text, &events), expected);
    }
    assert_eq!(type_keys(&config.text, "w e r t"), "que ");

    // Shift still works for what comes after it
    let mut events = shifted("w");
    events.splice(3.., [tap("q").to_vec(), tap("q").to_vec()].concat());
    assert_eq!(simulate(&config.text, &events), "Qu,AA");
}

#[test]
fn words_with_a_key_that_is_still_down() {
    let config = kanata(
        r#"{
            "name": "Held",
            "board": "ansi",
            "layers": { "main": ["l ing n &mgc 1 é", "spc a i"] },
            "magic": { "mgc": { "l": "ly", "n": "ion", "1": "11", "é": "éé", " ": "a b" } },
            "combos": { "main": { "a i": "and" } },
            "fingering": ["0 1 2 3 4 5", "0 1 2"]
        }"#,
    )
    .text;

    for (first, second, expected) in [
        ("q", "r", "lly"),
        ("e", "r", "nion"),
        ("e", "w", "ning"),
        ("t", "r", "111"),
        ("y", "r", "ééé"),
        ("a", "r", " a b"),
    ] {
        let press = [first, second].map(|key| (key, KeyValue::Press));
        let release = [first, second].map(|key| (key, KeyValue::Release));
        let events = [press, release, tap("q")].concat();
        assert_eq!(simulate(&config, &events), format!("{expected}l"));
    }
    let chord = ["s", "d"].map(|key| (key, KeyValue::Press));
    let release = ["s", "d"].map(|key| (key, KeyValue::Release));
    assert_eq!(simulate(&config, &[chord, release].concat()), "and");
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
