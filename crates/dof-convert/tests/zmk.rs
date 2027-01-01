//! Checks exported keymaps, and types on them with ZMK's native_sim if there is a workspace for it.

mod common;

use std::{collections::BTreeSet, fmt::Write, path::Path, process::Command};

use common::{Random, press};
use dof_convert::{Export, Format, Options, export};
use libdof::{
    Dof, Keyboard,
    dofinitions::{Key, SpecialKey},
    interaction::Pos,
};

const EVERYTHING: &str = r#"{
    "name": "Everything",
    "board": "ansi",
    "layers": {
        "main": [
            "b f &mgc p w  ' . u o y",
            "n s t d g  k r e a i",
            "q v c m x  l h , z j",
            "&sym the spc !sft rpt @num sft"
        ],
        "shift": [
            "B F * P W  7 ! U O Y",
            "N S T D G  K R E A I",
            "Q V C M X  L H ; Z J",
            "* * * * * * *"
        ],
        "num": [
            "1 2 3 4 5  6 7 8 9 0",
            "* * * * -  : ) * * *",
            "* * * * *  * * * * and",
            "~ ~ * * ~ * !@fun"
        ],
        "fun": [
            "_ + * * *  * * * * [",
            "* * * * *  * * * * ]",
            "* * * * *  * * * * *",
            "~ ~ * * ~ * *"
        ]
    },
    "hold": {
        "main": [
            "~ ~ ~ ~ ~  ~ ~ ~ ~ ~",
            "mt alt ctl sft ~  ~ sft ctl alt mt",
            "= ~ ~ ~ ~  ~ ~ @fun ~ ~",
            "~ ~ @num ~ ~ ~ ~"
        ]
    },
    "combos": { "main": { "n s": "-", "h ,": "&mgc", "p w": "e", "d g": "hi" }, "num": { "1 2": "/" } },
    "magic": {
        "mgc": { "a": "a", "b": "'", ".": "u", "!": "h", " ": "t", ";": ",", ":": "q", "7": "n", "t": "ion", "4": "k" }
    },
    "adaptive": { "u": ["e o"], "'": ["l f"], "y": [", u i"], ";": ["a s"], "7": ["b ."], "-": ["h r"] },
    "dead": {
        "sym": { "a": "@", "e": "\\*", "n": "&num2", "s": "ss", "spc": "^", ",": "<" },
        "num2": { "a": "1", "o": "{" }
    },
    "fingering": [
        "0 1 2 3 3 6 6 7 8 9", "0 1 2 3 3 6 6 7 8 9", "0 1 2 3 3 6 6 7 8 9", "4 4 4 5 5 5 5"
    ]
}"#;

const SYMBOLS_WITHOUT_SHIFT: &str = r#"{
    "name": "Symbols without shift",
    "board": "iso",
    "layers": {
        "main": ["a b c &mgc ; o", "d e f g .", ", h i j k", "spc sft"],
        "shift": ["A B C * , O", "D E F G 7", "- H I J K", "* *"]
    },
    "magic": { "mgc": { "a": "a", "b": ";", "c": ".", " ": "h", ",": "a", "7": "o", "o": ",", "-": "k" } },
    "adaptive": { "d": ["; e", ". , f"], "o": ["a b"], ".": ["i j"] },
    "fingering": ["0 1 2 3 3 6", "0 1 2 3 3", "0 1 2 3 3", "4 5"]
}"#;

const DUPLICATES: &str = r#"{
    "name": "Duplicates",
    "board": "ortho",
    "layers": {
        "main": ["a e u o &m , .", "b e i &m a , &m", "spc sft"],
        "shift": ["A E U O * - !", "B E I * A - *", "* *"]
    },
    "combos": { "main": { "a e": "&m" } },
    "magic": { "m": { "a": "o", "o": "a", "e": "e", ",": ",", ".": "b", "-": "i", " ": "." } },
    "adaptive": { "u": ["o i"], "-": ["b u"] },
    "fingering": ["0 1 2 3 6 7 8", "0 1 2 3 6 7 8", "4 5"]
}"#;

fn dof(json: &str) -> Dof {
    serde_json::from_str(json).unwrap()
}

fn zmk(json: &str) -> Export {
    export(&dof(json), Format::Zmk, &Options::default()).unwrap()
}

/// What the keys of the main layer do.
fn main_layer(keymap: &str) -> Vec<&str> {
    let (_, keys) = keymap.split_once("display-name = \"main\";").unwrap();
    let (_, keys) = keys.split_once("bindings = <").unwrap();
    let (keys, _) = keys.split_once(">;").unwrap();
    keys.split('&').skip(1).map(str::trim).collect()
}

fn behavior<'a>(keymap: &'a str, name: &str) -> &'a str {
    let start = keymap.find(&format!("{name}: {name} {{")).unwrap();
    keymap[start..].split("\n        };").next().unwrap()
}

/// A devicetree file with a key for each x, y and rotation.
fn board(keys: &[(i32, i32, i32)]) -> String {
    let keys = keys.iter().map(|(x, y, rotation)| {
        let (rx, ry) = (x + 50, y + 50);
        format!("<&key_physical_attrs 100 100 {x} {y} ({rotation}) {rx} {ry}> // , <>\n")
    });
    let keys = keys.collect::<Vec<_>>().join(", ");
    format!(
        "/* \"zmk,physical-layout\" */ / {{ x {{ compatible = \"zmk,physical-layout\"; keys = {keys}; }}; }};"
    )
}

/// Rows of keys on both sides, of which the last one is for the thumbs.
fn split(rows: i32, columns: i32) -> String {
    let mut keys = Vec::new();
    for y in 0..rows {
        for x in (0..columns).chain(columns + 2..2 * columns + 2) {
            let outer = x == 0 || x == 2 * columns + 1;
            keys.push((x * 100, y * 100 + if outer { 37 } else { 0 }, 0));
        }
    }
    for (x, rotation) in [(-2, 1200), (-1, 2400), (2, -2400), (3, -1200)] {
        keys.push(((columns + x) * 100, rows * 100 + 20, rotation));
    }
    board(&keys)
}

fn on_board(json: &str, board: String) -> Export {
    let options = Options { board: Some(board) };
    export(&dof(json), Format::Zmk, &options).unwrap()
}

const QWERTY: &str = r#"{
    "name": "Qwerty",
    "board": "ansi",
    "layers": { "main": [
        "q w e r t  y u i o p",
        "a s d f g  h j k l ;",
        "z x c v b  n m , . /",
        "~ ~ spc sft"
    ] },
    "fingering": [
        "LP LR LM LI LI  RI RI RM RR RP",
        "LP LR LM LI LI  RI RI RM RR RP",
        "LP LR LM LI LI  RI RI RM RR RP",
        "LP LT LT RT"
    ]
}"#;

#[test]
fn keys_are_in_the_order_of_the_board() {
    let letters = |row: &str| {
        let keys = row.split_whitespace();
        keys.map(|key| {
            if key == "~" {
                "none".into()
            } else {
                format!("kp {key}")
            }
        })
        .collect::<Vec<_>>()
    };
    let expected = "
        ~ ~ ~ ~ ~ ~  ~ ~ ~ ~ ~ ~
        ~ Q W E R T  Y U I O P ~
        ~ A S D F G  H J K L SEMI ~
        ~ Z X C V B  N M COMMA DOT FSLH ~
        ~ SPACE LSHFT ~";

    let export = on_board(QWERTY, split(4, 6));
    assert_eq!(main_layer(&export.text), letters(expected));
    assert_eq!(
        export.lost,
        ["19 of the 52 keys on the keyboard aren't on the layout, so they do nothing"]
    );

    // Without outer columns and numbers
    let narrow =
        "Q W E R T Y U I O P A S D F G H J K L SEMI Z X C V B N M COMMA DOT FSLH ~ SPACE LSHFT ~";
    let export = on_board(QWERTY, split(3, 5));
    assert_eq!(main_layer(&export.text), letters(narrow));

    // With an angle mod, the letter for the pinky is all the way to the right
    let angle = QWERTY.replace("z x c v b", "x c v b z").replace(
        "\"LP LR LM LI LI  RI RI RM RR RP\",\n        \"LP LT",
        "\"LR LM LI LI LI  RI RI RM RR RP\",\n        \"LP LT",
    );
    let export = on_board(&angle, split(4, 6));
    assert_eq!(main_layer(&export.text), letters(expected));

    // Other fingers don't change the order of a row
    let other_fingers = QWERTY.replacen("LP LR LM LI LI", "LP LR LM LM LI", 1);
    let export = on_board(&other_fingers, split(4, 6));
    assert_eq!(main_layer(&export.text), letters(expected));
}

/// The names of keys, with `~` for keys that do nothing.
fn keys(rows: &str) -> Vec<String> {
    let keys = rows.split_whitespace();
    keys.map(|key| match key {
        "~" => "none".into(),
        key => format!("kp {key}"),
    })
    .collect()
}

#[test]
fn keys_go_to_the_same_place_on_real_boards() {
    // These have all kinds of keys around the ones for letters
    let jian = "
        ~ ~ Q W E R T  Y U I O P ~ ~
          ~ A S D F G  H J K L SEMI ~
          ~ Z X C V B  N M COMMA DOT FSLH ~
              ~ ~ SPACE  LSHFT ~ ~";
    let kyria = "
        Q W E R T  Y U I O P
        A S D F G  H J K L SEMI
        Z X C V B ~ ~  ~ ~ N M COMMA DOT FSLH
        ~ ~ ~ ~ SPACE  LSHFT ~ ~ ~ ~";
    let corne = "
        Q W E R T  Y U I O P
        A S D F G  H J K L SEMI
        Z X C V B  N M COMMA DOT FSLH
        ~ ~ SPACE  LSHFT ~ ~";
    let ortho = "
        ~ Q W E R T  Y U I O P ~
        ~ A S D F G  H J K L SEMI ~
        ~ Z X C V B  N M COMMA DOT FSLH ~
        ~ ~ ~ ~ ~ SPACE  LSHFT ~ ~ ~ ~ ~";
    let tkl = "
        ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~  ~ ~ ~
        ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~  ~ ~ ~
        ~ Q W E R T Y U I O P ~ ~ ~  ~ ~ ~
        ~ A S D F G H J K L SEMI ~ ~
        ~ Z X C V B N M COMMA DOT FSLH ~  ~
        ~ ~ ~ SPACE LSHFT ~ ~ ~  ~ ~ ~";
    let hhkb = "
        ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~ ~
        ~ Q W E R T Y U I O P ~ ~ ~
        ~ A S D F G H J K L SEMI ~ ~
        ~ Z X C V B N M COMMA DOT FSLH ~
        ~ ~ ~ SPACE LSHFT ~ ~";

    let split = ["ansi", "ortho", "colstag"].as_slice();
    for (board, layouts, expected) in [
        (include_str!("boards/jian_full.dtsi"), split, jian),
        (include_str!("boards/kyria_5column.dtsi"), split, kyria),
        (include_str!("boards/corne_5column.dtsi"), split, corne),
        (include_str!("boards/ortho_4x12.dtsi"), split, ortho),
        (include_str!("boards/tkl_ansi.dtsi"), &["ansi"], tkl),
        (include_str!("boards/60_hhkb.dtsi"), &["ansi"], hhkb),
    ] {
        for layout in layouts {
            let json = QWERTY.replace("ansi", layout);
            let export = on_board(&json, board.into());
            let context = format!("{layout} on {expected}");
            assert_eq!(main_layer(&export.text), keys(expected), "{context}");

            // Only the letters
            let json = json
                .replace(",\n        \"~ ~ spc sft\"", "")
                .replace(",\n        \"LP LT LT RT\"", "");
            let export = on_board(&json, board.into());
            let letters = expected.replace("SPACE", "~").replace("LSHFT", "~");
            assert_eq!(main_layer(&export.text), keys(&letters), "{context}");
        }
    }
}

#[test]
fn says_which_physical_layout_it_is_for() {
    let board = include_str!("boards/corne_5column.dtsi");
    let text = on_board(QWERTY, board.into()).text;
    let chosen = "chosen { zmk,physical-layout = &foostan_corne_5col_layout; };";
    assert!(text.contains(chosen), "{text}");
    assert!(!zmk(QWERTY).text.contains("chosen"));
}

#[test]
fn says_when_a_key_is_in_another_column() {
    // B is for the right hand, which has no place for another key next to N
    let json = QWERTY.replacen(
        "LP LR LM LI LI  RI RI RM RR RP\",\n        \"LP LT",
        "LP LR LM LI RI  RI RI RM RR RP\",\n        \"LP LT",
        1,
    );
    let export = on_board(&json, split(3, 6));
    let bottom = "~ Z X C V ~  N M COMMA DOT FSLH B";
    assert_eq!(main_layer(&export.text)[24..36], keys(bottom));
    let moved = "the place of the b key, it had to go to another column";
    assert!(export.lost.contains(&moved.into()), "{:?}", export.lost);
}

#[test]
fn says_when_layers_lead_to_each_other() {
    let json = r#"{
        "name": "Layers",
        "board": "ortho",
        "layers": {
            "main": ["a b @num"],
            "num": ["1 @sym *"],
            "sym": ["! @fun @num"],
            "fun": ["( ) *"]
        },
        "fingering": ["0 1 2"]
    }"#;
    let going = |export: Export| {
        let lost = export.lost.into_iter();
        lost.filter(|lost| lost.starts_with("going"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        going(zmk(json)),
        ["going from the sym layer to num, because ZMK can only go in one direction between them"]
    );
    assert!(going(zmk(&json.replace("@fun @num", "@fun *"))).is_empty());
}

#[test]
fn words_that_are_too_long_are_lost() {
    let json = |word: &str| {
        format!(
            r#"{{ "name": "Words", "board": "ortho", "layers": {{ "main": ["a {word}"] }}, "fingering": ["0 1"] }}"#
        )
    };
    let two = "abcdefghijklmnop";
    assert!(!zmk(&json(two)).lost.iter().any(|lost| lost.contains(two)));
    let long = zmk(&json("abcdefghijklmnopq"));
    assert!(long.lost.iter().any(|lost| lost.contains("more than 16")));
    assert_eq!(main_layer(&long.text), ["kp A", "none"]);
}

#[test]
fn keys_that_do_not_fit_are_lost() {
    let json = QWERTY.replace("~ ~ spc sft", "1 2 spc sft");
    let lost = on_board(&json.replace("LP LT LT RT", "LT LT LT RT"), split(3, 5)).lost;
    assert_eq!(lost[0], "the 1 key, there is no room for it");
}

#[test]
fn staggered_boards_need_the_same_shape() {
    // Normal ANSI, but a bit lower and with fewer keys on the bottom row
    let rows = [(0, 0), (100, 50), (200, 75), (300, 125)];
    let keys = rows.map(|(y, x)| (0..12).map(move |i| (x + i * 100, y + 25, 0)));
    let mut keys = keys.into_iter().flatten().collect::<Vec<_>>();
    keys.extend([(375, 425, 0), (1000, 425, 0)]);

    let export = on_board(QWERTY, board(&keys));
    assert_eq!(main_layer(&export.text)[13..15], ["kp Q", "kp W"]);
    assert_eq!(main_layer(&export.text)[25..27], ["kp A", "kp S"]);

    let options = Options {
        board: Some(board(&keys)),
    };
    let ortho = dof(&QWERTY.replace("ansi", "ortho"));
    let error = export_error(&ortho, &options);
    assert!(error.contains("rows are staggered"), "{error}");
}

fn export_error(dof: &Dof, options: &Options) -> String {
    export(dof, Format::Zmk, options).unwrap_err().to_string()
}

#[test]
fn says_what_is_wrong_with_a_board() {
    let error = |board: &str| {
        let options = Options {
            board: Some(board.into()),
        };
        export_error(&dof(QWERTY), &options)
    };
    let one = split(3, 5);
    assert!(error("/ { };").contains("no zmk,physical-layout"));
    assert!(error(&(one.clone() + &one)).contains("2 physical layouts"));
    assert!(error(&one.replacen("100 100", "100 WIDE", 1)).contains("can't read the key"));
    assert!(error(&board(&[(0, 0, 0), (100, 0, 0)])).contains("at least 5 columns"));
}

#[test]
fn behaviors() {
    let text = zmk(EVERYTHING).text;

    // Shift keeps working in a swap, and is hidden for a symbol that doesn't need it
    let key = behavior(&text, "key_e");
    assert!(key.contains("bindings = <&rules_e>, <&kp E>;"), "{key}");
    assert!(key.contains("keep-mods"), "{key}");
    let key = behavior(&text, "key_comma");
    assert!(
        key.contains("<&rules_comma>, <&remember_key_comma>;"),
        "{key}"
    );
    assert!(!key.contains("keep-mods"), "{key}");

    let magic = behavior(&text, "magic_mgc");
    for rule in [
        "{ trigger-keys = <A>; bindings = <&kp A>; }",
        "{ trigger-keys = <DOT>; strict-modifiers; bindings = <&kp U>; }",
        "{ trigger-keys = <LS(N1) RS(N1)>; bindings = <&kp H>; }",
        "{ trigger-keys = <T>; bindings = <&word_ion>; }",
        "bindings = <&none>;",
    ] {
        assert!(magic.contains(rule), "{rule} in {magic}");
    }

    for part in [
        "#define HOLD_MS 200\n",
        "#define ONE_SHOT_MS 1000\n",
        "url-base: https://github.com/urob\n",
        "The revision of zmk has to be main as well.",
        "&sk {\n    release-after-ms = <ONE_SHOT_MS>;\n    quick-release;\n};",
        "&hold_kp_kp LCTRL T ",
        "key-positions = <26 27>;",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }

    // Nothing that isn't used
    let text = zmk(QWERTY).text;
    assert!(!text.contains("#define") && !text.contains("behaviors {") && !text.contains("urob"));
}

#[test]
fn keys_do_not_share_a_magic_key() {
    let text = zmk(r#"{
        "name": "Labels",
        "board": "ortho",
        "layers": { "main": ["&a! &a? &a!"] },
        "magic": { "a!": { "x": "y" }, "a?": { "x": "z" } },
        "fingering": ["0 1 2"]
    }"#)
    .text;
    assert_eq!(main_layer(&text), ["magic_a_", "magic_a__2", "magic_a__3"]);
}

#[test]
fn magic_key_on_shift_types_the_key_below_it() {
    let result = zmk(r#"{
            "name": "Shift",
            "board": "ansi",
            "layers": { "main": ["a b"], "shift": ["&mgc B"] },
            "magic": { "mgc": { "b": "a" } },
            "fingering": ["0 1"]
        }"#)
    .text;
    assert_eq!(main_layer(&result), ["key_a", "kp B"]);
    assert!(behavior(&result, "key_a").contains("<&kp A>, <&magic_mgc>"));
    assert!(behavior(&result, "magic_mgc").contains("bindings = <&kp A>"));
}

#[test]
fn enter_and_tab_in_text() {
    let result = zmk(r#"{
            "name": "Whitespace",
            "board": "ansi",
            "layers": { "main": ["a b &mgc"] },
            "magic": { "mgc": { "a": "\n", "b": "x\t", "\n": "b" } },
            "fingering": ["0 1 2"]
        }"#)
    .text;
    assert!(result.contains("bindings = <&kp RET>"), "{result}");
    assert!(result.contains("&kp X &kp TAB"), "{result}");
    assert!(result.contains("trigger-keys = <RET>"), "{result}");
}

#[test]
fn says_what_is_lost() {
    let lost = zmk(r#"{
        "name": "Too much",
        "board": "ortho",
        "layers": { "main": ["é &mgc rpt a b &acc café"], "shift": ["É * * A B * *"] },
        "combos": { "shift": { "A B": "c" } },
        "magic": { "mgc": { "ab": "c", "a": "é", "ñ": "b" } },
        "adaptive": { "ba": ["a b"] },
        "dead": { "acc": { "a": "á" } },
        "fingering": ["0 1 2 3 3 6 6"]
    }"#)
    .lost;
    let expected = [
        "the order of the keys",
        "the combo for c on the shift layer",
        "these characters, which aren't on a US keyboard: á é ñ",
        "rules after more than one character, because only the last key is remembered: 'ab' 'ba'",
        "a magic key right after pressing shift",
        "a repeat key right after pressing shift",
        "pressing shift after a dead key",
    ];
    assert_eq!(lost.len(), expected.len(), "{lost:#?}");
    for (lost, expected) in lost.iter().zip(expected) {
        assert!(lost.starts_with(expected), "{lost}");
    }
}

/// Presses or releases the key at an index, and then waits for some ms.
type Event = (usize, bool, u32);

const FAST: u32 = 12;
const HELD: u32 = 250;

/// What a system set to US qwerty would type.
fn simulate(workspace: &Path, keymap: &str, keys: usize, events: &[Event]) -> String {
    let config = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zmk-config");
    // The build remembers the folder of the keymap, so another checkout needs another build
    let build_folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zmk-build");
    std::fs::create_dir_all(&config).unwrap();

    let mut keymap = format!(
        "#include <dt-bindings/zmk/kscan_mock.h>\n{keymap}\n&kscan {{\n    rows = <1>;\n    columns = <{keys}>;\n    events = <\n"
    );
    for (key, is_press, wait) in events {
        let event = if *is_press { "PRESS" } else { "RELEASE" };
        writeln!(keymap, "ZMK_MOCK_{event}(0,{key},{wait})").unwrap();
    }
    keymap += ">;\n};\n";
    std::fs::write(config.join("native_sim.keymap"), keymap).unwrap();

    let build = Command::new("west")
        .current_dir(workspace)
        .args("build -s zmk/app -b native_sim//zmk_test_mock -p auto -d".split(' '))
        .arg(&build_folder)
        .arg("--")
        .arg("-DCONFIG_ASSERT=y")
        .arg(format!("-DZMK_CONFIG={}", config.display()))
        .output()
        .expect("west has to be installed");
    assert!(
        build.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let output = Command::new(build_folder.join("zephyr/zmk.exe"))
        .arg("-no-rt")
        .output()
        .unwrap();
    let output = String::from_utf8_lossy(&output.stdout);

    let hex = |text: &str| u8::from_str_radix(text.get(..2)?, 16).ok();
    let mut typed = String::new();
    let mut pressed = None;
    let (mut held, mut sent) = (0, BTreeSet::new());
    for line in output.lines() {
        assert!(
            !line.contains("<err>") && !line.contains("messages dropped"),
            "{line}"
        );
        if line.contains("kscan_mock_work_handler_0: ev") {
            if line.ends_with("state 0") {
                held -= 1;
            } else {
                assert!(held > 0 || sent.is_empty(), "{sent:?} is stuck at {line}");
                held += 1;
            }
        } else if let Some((_, release)) =
            line.split_once("hid_listener_keycode_released: usage_page 0x07 keycode 0x")
        {
            sent.remove(&hex(release).unwrap());
        } else if let Some((_, press)) =
            line.split_once("hid_listener_keycode_pressed: usage_page 0x07 keycode 0x")
        {
            pressed = hex(press);
            // A one-shot shift stays down after its key is released
            sent.extend(pressed.filter(|key| *key < 0xe0));
        } else if let Some((_, modifiers)) = line.split_once("Modifiers set to 0x")
            // Shift can be hidden from the system, so only what is sent counts
            && let Some(key) = pressed.take()
        {
            let base = match key {
                0x04..=0x1d => char::from(b'a' + key - 0x04),
                0x1e..=0x26 => char::from(b'1' + key - 0x1e),
                0x27..=0x38 => char::from(b"0\n\x1b\x08\t -=[]\\\\;'`,./"[usize::from(key - 0x27)]),
                // The unused keys, which do nothing
                0x8d..=0x8f | 0x95..=0x98 | 0xe0..=0xe7 => continue,
                key => panic!("unexpected key {key:#x}"),
            };
            let is_shifted = hex(modifiers).unwrap() & 0x22 != 0;
            let key = Key::Char(base);
            let key = if is_shifted && base != ' ' {
                key.shifted()
            } else {
                key
            };
            typed.extend(key.char_output());
        }
    }
    typed
}

fn tap(key: usize) -> [Event; 2] {
    [(key, true, FAST), (key, false, FAST)]
}

struct Typist {
    dof: Dof,
    keys: Vec<(usize, Pos, Key)>,
    expected: String,
    events: Vec<Event>,
    /// How much was typed before each part of the events.
    starts: Vec<(usize, usize)>,
    random: Random,
}

/// Something that can be pressed, held, or is for the next key.
#[derive(Clone, Copy)]
enum With {
    Key(usize),
    Hold(usize),
    OneShot(usize),
}

impl Typist {
    fn new(json: &str, seed: u64) -> Self {
        let dof = dof(json);
        let rows = dof.main_layer().rows().enumerate();
        let keys = rows.flat_map(|(y, row)| {
            row.iter()
                .enumerate()
                .map(move |(x, key)| (Pos::new(y, x), key.clone()))
        });
        Self {
            keys: keys
                .enumerate()
                .map(|(i, (pos, key))| (i, pos, key))
                .collect(),
            dof,
            expected: String::new(),
            events: Vec::new(),
            starts: Vec::new(),
            random: Random(seed),
        }
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.random.below(from.len())].clone()
    }

    /// All ways to do what this key does while it's held.
    fn ways(&self, held: &Key) -> Vec<With> {
        let mut ways = Vec::new();
        for (i, pos, key) in &self.keys {
            match key {
                key if key == held => ways.push(With::Key(*i)),
                Key::OneShot(one_shot) if one_shot.held() == *held => ways.push(With::OneShot(*i)),
                _ => {}
            }
            if self.dof.hold("main", *pos) == Some(held) {
                ways.push(With::Hold(*i));
            }
        }
        ways
    }

    /// What a key on the main layer types, if it's not for the next key.
    fn types(&self, key: &Key, shift: bool) -> Option<String> {
        match key {
            Key::Magic { label } if self.dof.dead().key(label).is_some() => None,
            Key::Magic { label } if !shift => {
                // ZMK only remembers one character
                let last = self.expected.chars().last()?.to_lowercase().to_string();
                let output = self.dof.magic().key(label)?.rule(&last);
                Some(output.unwrap_or_default().to_string())
            }
            Key::Word(text) => (!shift).then(|| text.clone()),
            Key::Special(SpecialKey::Repeat) => {
                let last = self.expected.chars().last()?;
                // Repeating these is a known limit
                let is_known = last.is_alphabetic() && !shift;
                is_known.then(|| last.to_string())
            }
            Key::Special(SpecialKey::Space) | Key::Char(_) | Key::Magic { .. } => Some(
                press(&self.dof, &self.expected, key, shift)
                    .0
                    .into_iter()
                    .collect(),
            ),
            _ => None,
        }
    }

    fn wait(&mut self, ms: u32) {
        if let Some((.., wait)) = self.events.last_mut() {
            *wait += ms;
        }
    }

    fn tap(&mut self, key: usize) {
        self.events.extend(tap(key));
        // Words take a while
        let next = self.keys[key].2.clone();
        if !matches!(next, Key::Char(_) | Key::Special(_)) {
            self.wait(60);
        }
    }

    fn step(&mut self) {
        let keys = self.keys.clone();
        let (first, pos, first_key) = self.pick(&keys);
        let shift = self.ways(&Key::Special(SpecialKey::Shift));
        let layers = self
            .dof
            .layers()
            .keys()
            .filter(|name| *name != "main" && *name != "shift");
        let layers = layers
            .flat_map(|label| {
                let ways = self.ways(&Key::Layer {
                    label: label.clone(),
                });
                ways.into_iter().map(|way| (label.clone(), way))
            })
            .collect::<Vec<_>>();

        match self.random.below(12) {
            0 | 1 if !shift.is_empty() => {
                let way = self.pick(&shift);
                let (second, _, second_key) = self.pick(&keys);
                // Only the first of two keys that overlap gets a capital
                if let With::OneShot(one_shot) = way
                    && first != second
                    && matches!((&first_key, &second_key), (Key::Char(_), Key::Char(_)))
                {
                    self.expected += &self.types(&first_key, true).unwrap();
                    self.expected += &self.types(&second_key, false).unwrap();
                    self.events.extend(tap(one_shot));
                    // Slower than a combo
                    self.events
                        .extend([(first, true, 60), (second, true, FAST)]);
                    self.events
                        .extend([(first, false, FAST), (second, false, 60)]);
                    return;
                }
                self.with(way, first, |typist| {
                    // A magic key right after shift is a known limit
                    let is_magic = first_key.is_magic();
                    (!is_magic)
                        .then(|| typist.types(&first_key, true))
                        .flatten()
                });
            }
            // A magic key with shift
            2 if !shift.is_empty() => {
                let letters = keys
                    .iter()
                    .filter(|(.., key)| matches!(key, Key::Char(c) if c.is_alphabetic()));
                let letters = letters.cloned().collect::<Vec<_>>();
                let magic = keys.iter().find(|(_, _, key)| {
                    key.magic_label()
                        .is_some_and(|label| self.dof.magic().key(label).is_some())
                });
                let (letter, _, key) = self.pick(&letters);
                let Some((magic, _, magic_key)) = magic else {
                    return;
                };
                let way = self.pick(&shift);
                if matches!(way, With::OneShot(_)) || way.key() == letter {
                    return;
                }
                let typed = self.types(&key, true).unwrap();
                self.expected += &typed;
                let label = magic_key.magic_label().unwrap();
                let output = self
                    .dof
                    .magic()
                    .key(label)
                    .unwrap()
                    .rule(&typed.to_lowercase());
                let output = match output {
                    Some(word) if word.len() > 1 => word.to_uppercase(),
                    _ => self.types(magic_key, true).unwrap(),
                };
                self.expected += &output;
                self.down(way);
                self.tap(letter);
                self.tap(*magic);
                self.up(way);
            }
            3 | 4 if !layers.is_empty() => {
                let (layer, way) = self.pick(&layers);
                let key = self.dof.layers()[&layer].get_key(pos).unwrap().clone();
                self.with(way, first, |typist| match key {
                    Key::Transparent => typist.types(&first_key, false),
                    Key::Char(c) => Some(c.into()),
                    Key::Word(text) => Some(text),
                    _ => None,
                });
            }
            5 if !self.dof.dead().is_empty() && first_key.magic_label().is_some() => {
                self.dead_key(first, &first_key);
            }
            _ => {
                let Some(output) = self.types(&first_key, false) else {
                    return;
                };
                let (second, second_pos, second_key) = self.pick(&keys);

                let combo = self.dof.combos().0.get("main").and_then(|combos| {
                    let is_same = |keys: &[Pos]| keys.contains(&pos) && keys.contains(&second_pos);
                    combos
                        .iter()
                        .find(|(keys, _)| first != second && is_same(keys))
                });
                if let Some((_, combo)) = combo {
                    let output = self.types(&combo.clone(), false).unwrap();
                    self.expected += &output;
                    self.roll(first, second);
                    self.wait(60);
                    return;
                }

                self.expected += &output;
                let overlaps = first != second && output.chars().count() == 1;
                match self.types(&second_key, false).filter(|_| overlaps) {
                    Some(output) => {
                        self.expected += &output;
                        self.roll(first, second);
                        self.wait(60);
                    }
                    None => self.tap(first),
                }
            }
        }
    }

    fn roll(&mut self, first: usize, second: usize) {
        self.events.extend([
            (first, true, FAST),
            (second, true, FAST),
            (first, false, FAST),
            (second, false, FAST),
        ]);
    }

    fn dead_key(&mut self, first: usize, key: &Key) {
        let Some(mut dead) = self.dof.dead().key(key.magic_label().unwrap()).cloned() else {
            return;
        };
        self.tap(first);
        loop {
            let rules = dead.rules().clone().into_iter().collect::<Vec<_>>();
            let (trigger, output) = self.pick(&rules);
            let (key, ..) = *self.keys.iter().find(|(.., key)| *key == trigger).unwrap();
            self.tap(key);
            self.wait(60);
            match output {
                Key::Char(c) => return self.expected.push(c),
                Key::Word(text) => return self.expected += &text,
                next => {
                    dead = self
                        .dof
                        .dead()
                        .key(next.magic_label().unwrap())
                        .unwrap()
                        .clone()
                }
            }
        }
    }

    fn down(&mut self, way: With) {
        match way {
            With::Key(key) => self.events.push((key, true, FAST)),
            With::OneShot(key) => self.events.extend(tap(key)),
            With::Hold(key) => self.events.push((key, true, HELD)),
        }
    }

    fn up(&mut self, way: With) {
        if let With::Key(key) | With::Hold(key) = way {
            self.events.push((key, false, FAST));
        }
    }

    /// Taps a key with shift or a layer.
    fn with(&mut self, way: With, key: usize, output: impl FnOnce(&Self) -> Option<String>) {
        let Some(output) = output(self).filter(|_| way.key() != key) else {
            return;
        };
        self.expected += &output;
        self.down(way);
        self.tap(key);
        self.up(way);
    }
}

impl With {
    fn key(self) -> usize {
        let (Self::Key(key) | Self::Hold(key) | Self::OneShot(key)) = self;
        key
    }
}

fn assert_types_the_same(workspace: &Path, json: &str, seed: u64) {
    let mut typist = Typist::new(json, seed);
    // Something for the first magic key to look at
    let space = typist
        .keys
        .iter()
        .find(|(.., key)| *key == Key::Special(SpecialKey::Space));
    let space = space.unwrap().0;
    typist.expected.push(' ');
    typist.tap(space);

    for _ in 0..2500 {
        typist
            .starts
            .push((typist.expected.chars().count(), typist.events.len()));
        typist.step();
    }

    let keys = typist.keys.len();
    let typed = simulate(workspace, &zmk(json).text, keys, &typist.events);
    let expected = &typist.expected;
    if typed != *expected {
        let same = typed
            .chars()
            .zip(expected.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let (_, start) = typist
            .starts
            .iter()
            .rfind(|(typed, _)| *typed <= same)
            .unwrap();
        let part = |s: &str| {
            s.chars()
                .skip(same.saturating_sub(8))
                .take(16)
                .collect::<String>()
        };
        panic!(
            "{} with seed {seed} is different after {same} of {} characters\nexpected {:?}\n     got {:?}\nafter {:?}",
            typist.dof.name(),
            expected.chars().count(),
            part(expected),
            part(&typed),
            &typist.events[start.saturating_sub(8)..typist.events.len().min(start + 8)]
        );
    }
    println!(
        "{}: {} characters",
        typist.dof.name(),
        typed.chars().count()
    );
}

/// What random typing leaves out, for [`EVERYTHING`].
fn assert_special_cases(workspace: &Path) {
    const MAGIC: usize = 2;
    const A: usize = 18;
    const Q: usize = 20;
    const V: usize = 21;
    const COMMA: usize = 27;
    const DEAD: usize = 30;
    const SPACE: usize = 32;
    const REPEAT: usize = 34;
    const LAYER: usize = 35;
    const SHIFT: usize = 36;

    let press = |key| [(key, true, FAST)];
    let release = |key| [(key, false, 100)];
    let events = [
        // A combo on another layer
        &press(LAYER)[..],
        &[(0, true, FAST), (1, true, FAST), (0, false, FAST)],
        &release(1),
        // and a one-shot layer that is only on that layer
        &tap(SHIFT),
        &tap(1),
        &tap(1),
        &release(LAYER),
        // A character on a hold
        &[(Q, true, HELD), (Q, false, FAST)],
        // Magic, repeat and dead keys only know about the last key, which is shift here
        &tap(A),
        &press(SHIFT),
        &tap(MAGIC),
        &tap(REPEAT),
        &release(SHIFT),
        &tap(DEAD),
        &press(SHIFT),
        &tap(A),
        &release(SHIFT),
        // Repeating a symbol that's typed without shift on the shift layer does add shift
        &press(SHIFT),
        &tap(COMMA),
        &release(SHIFT),
        &tap(REPEAT),
        // and it hides shift for as long as it's down
        &press(SHIFT),
        &[(COMMA, true, FAST), (V, true, FAST), (COMMA, false, FAST)],
        &release(V),
        &release(SHIFT),
        &tap(SPACE),
    ];
    let keymap = zmk(EVERYTHING).text;
    let typed = simulate(workspace, &keymap, 37, &events.concat());
    assert_eq!(typed, "/+2=aA;:;v ");
}

/// Needs a west workspace with ZMK and zmk-adaptive-key, see the readme.
#[test]
#[ignore = "needs a ZMK workspace"]
fn random_typing_in_native_sim() {
    let workspace = std::env::var("ZMK_WORKSPACE").expect("ZMK_WORKSPACE has to be set");

    let mut opal: serde_json::Value =
        serde_json::from_str(include_str!("../../../example_dofs/opal.dof")).unwrap();
    opal["layers"]["main"]
        .as_array_mut()
        .unwrap()
        .push("spc sft".into());
    opal["fingering"]
        .as_array_mut()
        .unwrap()
        .push("LT RT".into());

    let layouts = [
        &opal.to_string(),
        include_str!("../../../example_dofs/home_row_mods.dof"),
        SYMBOLS_WITHOUT_SHIFT,
        DUPLICATES,
        EVERYTHING,
    ];
    for layout in layouts {
        assert_types_the_same(Path::new(&workspace), layout, 1);
    }
    assert_special_cases(Path::new(&workspace));
}
