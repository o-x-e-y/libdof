use std::{collections::BTreeSet, process::Command};

use dof_convert::{Export, Format, Import, Options, export, import};
use libdof::{
    Dof, Keyboard,
    dofinitions::{Finger, FormFactor, Key, SpecialKey},
    interaction::Pos,
};
use serde_json::{Value, json};

const EXAMPLES: [(&str, &str); 11] = [
    ("opal", include_str!("../../../example_dofs/opal.dof")),
    ("buggy", include_str!("../../../example_dofs/buggy.dof")),
    ("maximal", include_str!("../../../example_dofs/maximal.dof")),
    (
        "minimal",
        include_str!("../../../example_dofs/minimal_valid.dof"),
    ),
    (
        "international",
        include_str!("../../../example_dofs/us_international.dof"),
    ),
    ("two_hands", TWO_HANDS),
    ("combos", COMBOS),
    (
        "home_row_mods",
        include_str!("../../../example_dofs/home_row_mods.dof"),
    ),
    ("holds", HOLDS),
    ("two_spaces", TWO_SPACES),
    ("rotation", ROTATION),
];

const TWO_SPACES: &str = r#"{
    "name": "Two spaces",
    "board": "ansi",
    "layers": { "main": ["a b spc", "c", "~ ~ ~ spc"] },
    "fingering": ["0 1 3", "0", "0 0 4 5"]
}"#;

const ROTATION: &str = r#"{
    "name": "Rotation",
    "board": "iso",
    "layers": { "main": ["a b c \\* @", "d e f &one &two", "( ) < \\~ > g", "~ ~ spc"] },
    "magic": { "one": { "a": "b", "qu": "ick", "*": "a" }, "two": { "a": "a", "b": "b" } },
    "adaptive": { "a": ["b c \\*", "d e"], "da": ["b c \\*", "@ f", "d e"] },
    "fingering": ["0 1 2 3 3", "0 1 2 3 3", "0 1 2 3 3 3", "4 4 4"]
}"#;

const TWO_HANDS: &str = r#"{
    "name": "Two hands",
    "board": "ansi",
    "layers": { "main": ["y a rpt b y", "~ c", "~ ~ spc e"] },
    "fingering": ["0 1 3 6 7", "0 1", "0 0 4 5"]
}"#;

const COMBOS: &str = r#"{
    "name": "Combos",
    "board": "colstag",
    "layers": { "main": ["é b c d e", "f g h i j"] },
    "combos": { "main": { "é b": "ß", "c d": "tab" } },
    "adaptive": { "b": ["c d"] },
    "fingering": ["0 1 2 3 3", "0 1 2 3 3"]
}"#;

const HOLDS: &str = r#"{
    "name": "Holds",
    "board": "ansi",
    "layers": { "main": ["a b &mgc rpt d", "e f g", "~ ~ spc !sft"] },
    "hold": { "main": ["x @ é z b", "sft x spc", "~ ~ y ~"] },
    "magic": { "mgc": { "x": "b" } },
    "fingering": ["0 1 2 3 3", "0 1 2", "0 0 4 5"]
}"#;

fn mana2(dof: &str) -> Export {
    export(
        &serde_json::from_str(dof).unwrap(),
        Format::Mana2,
        &Options::default(),
    )
    .unwrap()
}

fn json(text: &str) -> Value {
    let (_, json) = text.split_once('\n').unwrap();
    serde_json::from_str(json).unwrap()
}

fn rules(file: &Value) -> Vec<(&str, &str)> {
    let rules = file["magic"]["rules"].as_array().unwrap().iter();
    rules
        .map(|rule| {
            (
                rule["inputs"].as_str().unwrap(),
                rule["output"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn a_letter_on_both_hands_and_repeat_become_magic_keys() {
    let export = mana2(TWO_HANDS);
    let file = json(&export.text);

    assert_eq!(file["layout"]["fingers"], json!(["y a * b @", "skip c"]));
    assert_eq!(file["layout"]["thumbs"], json!(["space", "e"]));
    assert_eq!(file["fingermap"], json!(["0 1 3 6 7", "0 1"]));
    assert_eq!(file["board"]["rowOrColumnStagger"], json!([0.0, 0.25]));

    let rules = rules(&file);
    assert!(rules.contains(&("a*", "aa")));
    // The second y is for after the left hand
    assert!(rules.contains(&("a@", "ay")));
    assert!(!rules.contains(&("b@", "by")));
    assert_eq!(export.lost.len(), 1, "{:?}", export.lost);
}

#[test]
fn swaps_combos_and_column_stagger() {
    let export = mana2(COMBOS);
    let file = json(&export.text);

    assert_eq!(rules(&file), [("bc", "bd"), ("bd", "bc")]);
    assert_eq!(file["combos"], json!([{ "inputs": ["éb"], "output": "ß" }]));
    assert_eq!(file["board"]["isRowStaggered"], json!(false));
    assert_eq!(
        file["board"]["rowOrColumnStagger"],
        json!([0.45, 0.15, 0.0, 0.15, 0.3])
    );
    assert_eq!(export.lost.len(), 2, "{:?}", export.lost);
}

#[test]
fn only_characters_stay_on_a_hold() {
    let export = mana2(HOLDS);
    let file = json(&export.text);

    // @ is on a hold, so it can't be the symbol for a key
    assert_eq!(
        file["layout"]["fingers"],
        json!(["(a x) (b @) (* é) (# z) d", "e f g"])
    );
    assert_eq!(file["layout"]["thumbs"], json!(["space", ""]));
    assert!(rules(&file).contains(&("é#", "éé")));
    assert_eq!(
        export.lost,
        [
            "these keys: !sft",
            "what keys do while they're held: b sft spc x y",
            "on akl.gg, keys with a character on a hold, because it leaves out the whole key"
        ]
    );
}

#[test]
fn only_one_space_key_is_written() {
    let export = mana2(TWO_SPACES);
    let file = json(&export.text);

    assert_eq!(file["layout"]["fingers"], json!(["a b space", "c"]));
    assert_eq!(file["layout"]["thumbs"], json!(["", ""]));
    assert_eq!(export.lost.len(), 1, "{:?}", export.lost);
}

fn read(text: &str) -> Import {
    import(text, Format::Mana2).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

/// A layout with three rows on an ortho board, and space on the left thumb.
fn file(fingers: [&str; 3], rules: &[(&str, &str)]) -> String {
    let rules = rules
        .iter()
        .map(|(inputs, output)| json!({ "inputs": inputs, "output": output }))
        .collect::<Vec<_>>();
    json!({
        "layout": { "fingers": fingers, "thumbs": ["space"] },
        "fingermap": ["0 1 2 3 3 6 6 7 8 9", "0 1 2 3 3 6 6 7 8 9", "0 1 2 3 3 6 6 7 8 9"],
        "board": { "isRowStaggered": true, "rowOrColumnStagger": [0, 0, 0] },
        "magic": { "rules": rules }
    })
    .to_string()
}

fn main_layer(dof: &Dof) -> Vec<String> {
    let rows = dof.main_layer().rows();
    rows.map(|row| row.iter().map(Key::to_string).collect::<Vec<_>>().join(" "))
        .collect()
}

/// What each key of a finger types after each lead. Keys that mana2 doesn't have are left out.
fn typing(dof: &Dof, leads: &BTreeSet<String>) -> Vec<(u8, Vec<String>)> {
    let output = |key: &Key, lead: &str| match key {
        Key::Char(_) => dof.adaptive().output(lead, key).to_string(),
        Key::Special(SpecialKey::Repeat) => lead.chars().last().unwrap().to_string(),
        key => {
            let magic = dof.magic().key(key.magic_label().unwrap()).unwrap();
            magic.rule(lead).unwrap_or_default().to_string()
        }
    };

    let is_magic = |key: &Key| {
        key.magic_label()
            .is_some_and(|l| dof.magic().key(l).is_some())
    };
    let mut keys = dof
        .main_layer()
        .keys()
        .zip(dof.fingering().keys())
        .filter(|(key, _)| {
            key.is_char() || is_magic(key) || **key == Key::Special(SpecialKey::Repeat)
        })
        .map(|(key, finger)| {
            let outputs = leads.iter().map(|lead| output(key, lead)).collect();
            (*finger as u8, outputs)
        })
        .collect::<Vec<_>>();
    keys.sort_by_key(|(finger, _)| *finger);
    keys
}

fn assert_types_the_same(a: &Dof, b: &Dof, name: &str) {
    let chars = a.main_layer().keys().filter_map(Key::char_output);
    let magic = a.magic().keys().values().flat_map(|key| key.leading());
    let rules = magic.chain(a.adaptive().leading()).map(String::from);
    let leads = chars.map(String::from).chain(rules).collect();

    assert_eq!(typing(a, &leads), typing(b, &leads), "{name}");
}

#[test]
fn reading_an_export_gives_the_same_layout() {
    for (name, dof) in EXAMPLES {
        let dof = serde_json::from_str::<Dof>(dof).unwrap();
        let import = read(
            &export(&dof, Format::Mana2, &Options::default())
                .unwrap()
                .text,
        );

        assert_types_the_same(&dof, &import.dof, name);
        assert!(import.lost.is_empty(), "{name}: {:?}", import.lost);

        // Other boards have the position of each key, and only ANSI and ISO are recognized
        if ["opal", "minimal", "rotation"].contains(&name) {
            assert_eq!(dof.form_factor(), import.dof.form_factor(), "{name}");
            let rows = dof.board().rows().zip(import.dof.board().rows());
            assert!(rows.take(3).all(|(a, b)| a == b), "{name}");
        }
    }
}

#[test]
fn holds_and_combos_are_read() {
    let holds = read(&mana2(HOLDS).text).dof;
    let hold = |row, col| holds.hold("main", Pos::new(row, col)).map(Key::to_string);
    let first_row = [0, 1, 2, 3, 4].map(|col| hold(0, col).unwrap_or_default());
    assert_eq!(first_row, ["x", "@", "é", "z", ""]);
    assert_eq!(hold(1, 0), None);

    let combos = read(&mana2(COMBOS).text).dof;
    let expected = (vec![Pos::new(0, 0), Pos::new(0, 1)], Key::Char('ß'));
    assert_eq!(combos.combos().0["main"], [expected]);
}

#[test]
fn comments_nulls_and_groups() {
    let Import { dof, lost } = read(
        r#"// "fingers": {
        {
            "layout": {
                "fingers": [
                    "(a b) ( ) (< >) skip c", /* not a string: " */
                    "(<space repeat> $shift) (d $nav) <e /> $sym",
                ],
                "thumbs": ["repeat"],
            },
            "fingermap": ["0 1 2 3 3 3 3", "0 1 2 3", "9"],
            "board": { "rowOrColumnStagger": [1, 0.5, 0, 0, 0, 0, 0,], "splitAngle": null, "mirrorLeftRowStagger": true },
            "combos": [
                { "inputs": ["cd"], "output": "word" },
                { "inputs": ["dc"], "output": "x" },
                { "inputs": ["ab"], "output": "x" },
                { "inputs": ["c", "d"], "output": "x" },
            ],
            "layers": [{ "name": "/* nav //", "layer": [] }],
            "magic": null,
        } // the end"#,
    );

    assert_eq!(main_layer(&dof), ["a ( ) < ~ c", "spc d e", "rpt"],);
    assert_eq!(dof.hold("main", Pos::new(0, 0)), Some(&Key::Char('b')));
    assert_eq!(dof.hold("main", Pos::new(0, 3)), Some(&Key::Char('>')));
    assert_eq!(
        dof.hold("main", Pos::new(1, 0)),
        Some(&Key::Special(SpecialKey::Shift))
    );
    assert_eq!(dof.combos().0["main"].len(), 1);
    assert_eq!(lost.len(), 9, "{lost:#?}");
}

#[test]
fn half_rows_are_joined() {
    let Import { dof, lost } = read(
        r#"{
            "layout": { "fingers": ["a b", "c d", "e f", "g h", "i j", "k l"], "thumbs": ["space", "m"] },
            "fingermap": ["2 3", "6 7", "2 3", "6 7", "2 3", "6 7"],
            "board": { "isRowStaggered": true, "rowOrColumnStagger": [0, 0, 0.25, 0.25, 0.75, 0.75] }
        }"#,
    );

    assert_eq!(
        main_layer(&dof),
        ["a b c d", "e f g h", "i j k l", "~ ~ spc m"]
    );
    assert_eq!(dof.form_factor(), FormFactor::Ansi);
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn symbols_become_the_key_that_they_are() {
    let rules = [
        // Types l after everything, but l can't be on the layout twice because it's in a swap
        ("a@", "al"),
        ("l@", "ll"),
        ("n@", "nl"),
        ("al", "an"),
        ("an", "al"),
        // Always a
        ("l#", "la"),
        ("n#", "na"),
        // Looks like a repeat key, but has just one letter
        ("n%", "nn"),
        // An uppercase letter as the symbol
        ("aY", "ay"),
    ];
    let Import { dof, lost } = read(&file(["a l n @ #", "% Y", ""], &rules));

    assert_eq!(main_layer(&dof), ["a l n &mgc a", "&mgc2 &mgc3", "spc"]);
    assert_eq!(dof.magic().key("mgc2").unwrap().rule("n"), Some("n"));
    assert_eq!(dof.adaptive().output("a", &Key::Char('l')), &Key::Char('n'));
    // Unlike the other ones, % is something that people type
    assert_eq!(
        lost,
        ["characters that nothing types anymore, because the rules for their key replace them: %"]
    );
}

/// What a key types after some text. The key is what's in that place in the first row of the file.
fn press(dof: &Dof, row: &str, lead: &str, key: &str) -> String {
    let col = row.split(' ').position(|other| other == key).unwrap();
    let magic = |label| {
        let magic = dof.magic().key(label).unwrap();
        let mut ends = lead.char_indices().map(|(i, _)| &lead[i..]);
        ends.find_map(|end| magic.rule(end)).unwrap_or_default()
    };

    match dof.main_layer().get_key(Pos::new(0, col)).unwrap() {
        Key::Special(SpecialKey::Space) => " ".into(),
        Key::Special(SpecialKey::Repeat) => lead.chars().last().unwrap().into(),
        Key::Magic { label } => magic(label).into(),
        key => dof
            .adaptive()
            .output(lead, key)
            .char_output()
            .unwrap()
            .into(),
    }
}

type Rules<'a> = &'a [(&'a str, &'a str)];

/// With the text before it, the key and what mana2's rules say that it types.
type Presses<'a> = &'a [(&'a str, &'a str, &'a str)];

#[test]
fn keys_type_what_the_rules_say() {
    let tests: [(&str, Rules, Presses, &[&str]); 9] = [
        (
            "a b c @",
            &[("a@", "ab"), ("b@", "bb"), ("ab", "ac"), ("ac", "ab")],
            &[
                ("a", "@", "b"),
                ("b", "@", "b"),
                ("a", "b", "c"),
                ("a", "c", "b"),
                ("b", "c", "c"),
            ],
            &[],
        ),
        // Repeat, and a second key for c
        (
            "a b c * #",
            &[
                ("a*", "aa"),
                ("b*", "bb"),
                ("c*", "cc"),
                ("a#", "ac"),
                ("b#", "bc"),
            ],
            &[
                ("a", "*", "a"),
                ("c", "*", "c"),
                ("a", "#", "c"),
                ("b", "#", "c"),
            ],
            &[],
        ),
        // Rules can type more than one character, and be for more than one
        (
            "a b @",
            &[("a@", "abab"), ("ba@", "baa")],
            &[("a", "@", "bab"), ("ba", "@", "a"), ("aa", "@", "bab")],
            &[],
        ),
        // The swap after a is also there after da
        (
            "a b c d e f",
            &[("ab", "ac"), ("ac", "ab"), ("dae", "daf"), ("daf", "dae")],
            &[
                ("da", "b", "c"),
                ("da", "c", "b"),
                ("da", "e", "f"),
                ("a", "e", "e"),
                ("a", "b", "c"),
            ],
            &[],
        ),
        // Unless there's a rule against it
        (
            "a b c d",
            &[("ab", "ac"), ("ac", "ab"), ("dab", "dab"), ("dac", "dac")],
            &[
                ("da", "b", "b"),
                ("da", "c", "c"),
                ("a", "b", "c"),
                ("ba", "b", "c"),
            ],
            &[],
        ),
        // c would still have to type b after da
        (
            "a b c d e",
            &[("ab", "ac"), ("ac", "ab"), ("dab", "dae"), ("dae", "dab")],
            &[("da", "b", "e"), ("da", "e", "b"), ("a", "b", "c")],
            &["swaps that a longer rule for one of the keys breaks: dac -> dab"],
        ),
        (
            "a b c d @",
            &[
                ("ab", "ac"),
                ("ac", "ab"),
                ("Ab", "Ad"),
                ("Ad", "Ab"),
                ("a@", "ad"),
                ("A@", "Ab"),
            ],
            &[("a", "b", "c"), ("a", "d", "d"), ("a", "@", "d")],
            &[
                "rules after an uppercase letter that has other rules in lowercase: Ab -> Ad, Ad -> Ab, A@ -> Ab",
            ],
        ),
        (
            "a b c @",
            &[("Ab", "Ac"), ("Ac", "Ab"), ("B@", "Bc")],
            &[("A", "b", "c"), ("B", "c", "c"), ("b", "@", "c")],
            &["that rules are only for uppercase, they also work after the lowercase of: A, B"],
        ),
        (
            "a b [ =",
            &[("a[", "ab"), ("a=", "a["), ("b[", "b[")],
            &[("a", "[", "b"), ("b", "[", "["), ("a", "=", "[")],
            &[
                "characters that nothing types anymore, because the rules for their key replace them: [, =",
            ],
        ),
    ];

    for (row, rules, presses, expected) in tests {
        let Import { dof, lost } = read(&file([row, "", ""], rules));
        for (lead, key, output) in presses {
            assert_eq!(
                press(&dof, row, lead, key),
                *output,
                "{key} after {lead} in {row}"
            );
        }
        assert_eq!(lost, expected, "{row}");
    }
}

#[test]
fn shorter_swaps_that_are_still_in_the_file_are_reported() {
    let export = mana2(
        r#"{
            "name": "Exceptions",
            "board": "ansi",
            "layers": { "main": ["a b c d e", "~ ~ spc"] },
            "adaptive": { "a": ["b c"], "da": [], "ea": ["b d"] },
            "fingering": ["0 1 2 3 3", "3 3 4"]
        }"#,
    );
    assert_eq!(
        export.lost,
        [
            "that da turns off the swaps after a for these keys: b c",
            "that ea turns off the swaps after a for these keys: c"
        ]
    );
}

#[test]
fn inputs_can_be_a_text_or_a_list() {
    let text = file(["a b c @", "", ""], &[("a@", "aa"), ("b@", "bc")]);
    let text = text.replace(r#""a@""#, r#"["a@"]"#);
    let combo = |inputs| format!(r#"{{ "combos": [{{ "inputs": {inputs}, "output": "x" }}], "#);
    let with_text = read(&text.replacen('{', &combo(r#""ab""#), 1));
    let with_list = read(&text.replacen('{', &combo(r#"["ab"]"#), 1));

    assert_eq!(with_text, with_list);
    assert_eq!(with_text.dof.magic().key("mgc").unwrap().len(), 2);
    assert_eq!(with_text.dof.combos().0["main"].len(), 1);

    // Every input in a list is a rule of its own
    let text = text.replace(r#"["a@"]"#, r#"["a@", "ab@"]"#);
    let text = text.replace(r#""output":"aa""#, r#""output":"abc""#);
    let Import { dof, lost } = read(&text);
    let rules = dof.magic().key("mgc").unwrap();
    assert_eq!([rules.rule("a"), rules.rule("ab")], [Some("bc"), Some("c")]);
    assert!(lost.is_empty(), "{lost:?}");
}

#[test]
fn what_mana2_ignores_doesnt_make_a_file_unreadable() {
    let text = file(["a b @", "", ""], &[("a@", "aa")]);
    let text = text.replacen(
        r#""rules":["#,
        r#""magicKeys":["repeat","b"],"rules":[{"inputs":"b@"},{"output":"x"},"#,
        1,
    );
    let text = text.replacen(
        '{',
        r#"{ "layers": [{}], "combos": [{ "inputs": ["ab"] }], "#,
        1,
    );
    let Import { dof, lost } = read(&text);

    assert_eq!(main_layer(&dof), ["a b &mgc", "spc"]);
    assert_eq!(
        lost,
        [
            "the combo ab -> ",
            "rules that change more than what one key types: b@ -> ,  -> x",
            "a layer without a name"
        ]
    );
}

/// The positions of the keys on a layout with half rows.
fn half_rows(is_row_staggered: bool, stagger: &[f64]) -> (Dof, Vec<Vec<(f64, f64)>>) {
    let text = json!({
        "layout": { "fingers": ["a b", "c d", "e f", "g h", "i j", "k l"] },
        "fingermap": ["2 3", "6 7", "2 3 3", "6 7", "2 3", "6 7"],
        "board": { "isRowStaggered": is_row_staggered, "rowOrColumnStagger": stagger }
    });
    let Import { dof, lost } = read(&text.to_string());
    assert!(lost.is_empty(), "{lost:?}");

    // The extra finger in the third line isn't for the right hand
    assert_eq!(
        dof.fingering().rows().nth(1).unwrap()[2],
        Finger::RI,
        "{dof:?}"
    );
    let rows = dof.board().rows();
    let rows = rows.map(|row| row.iter().map(|key| (key.x(), key.y())).collect());
    let positions = rows.collect();
    (dof, positions)
}

#[test]
fn half_rows_keep_their_offsets() {
    let ansi = [
        vec![0.0, 0.25, 0.75],
        vec![0.0, 0.0, 0.25, 0.25, 0.75, 0.75],
    ];
    for stagger in ansi {
        assert_eq!(half_rows(true, &stagger).0.form_factor(), FormFactor::Ansi);
    }

    let (_, rows) = half_rows(true, &[0.0, 0.5, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(rows[0], [(0.0, 0.0), (1.0, 0.0), (2.5, 0.0), (3.5, 0.0)]);
    assert_eq!(rows[2], [(0.0, 2.0), (1.0, 2.0), (3.0, 2.0), (4.0, 2.0)]);

    // An offset for each column of a half, or for all columns
    let (_, rows) = half_rows(false, &[0.5, 0.25, 0.0]);
    assert_eq!(rows[0], [(0.0, 0.5), (1.0, 0.25), (2.0, 0.5), (3.0, 0.25)]);
    let (_, rows) = half_rows(false, &[0.5, 0.25, 0.0, 0.75]);
    assert_eq!(rows[1], [(0.0, 1.5), (1.0, 1.25), (2.0, 1.0), (3.0, 1.75)]);
}

#[test]
fn rules_that_dont_fit_are_reported() {
    let rules = [
        ("ab", "ac"),
        ("a@", "ab"),
        ("@@", "@b"),
        ("b@", "xy"),
        ("ax", "ay"),
        ("ah", "ab"),
        // @ is a magic key, so it can't trade places with c
        ("bc", "b@"),
        ("b@", "bc"),
    ];
    let Import { dof, lost } = read(&file(["a (b h) c @", "", ""], &rules));

    assert_eq!(main_layer(&dof), ["a b c &mgc", "spc"]);
    assert_eq!(dof.magic().key("mgc").unwrap().len(), 2);
    assert!(dof.adaptive().is_empty());
    assert_eq!(
        lost,
        [
            "rules that change more than what one key types: b@ -> xy",
            "rules for a key that isn't on the layout: ax -> ay",
            "rules for a character on a hold, which can't have rules: ah -> ab",
            "rules for after a magic key: @@ -> @b",
            "rules for a letter or punctuation key that doesn't trade places with another key: ab -> ac, bc -> b@",
        ]
    );
}

#[test]
fn broken_files_give_an_error() {
    let error = |text: &str| match import(text, Format::Mana2) {
        Ok(import) => panic!("{text} was read as {import:?}"),
        Err(e) => e.to_string(),
    };

    let whole = mana2(HOLDS).text;
    let whole = whole.trim_end();
    for (i, _) in whole.char_indices() {
        error(&whole[..i]);
    }

    let empty = file(["", "", ""], &[]);
    let valid = file(["a b", "c", ""], &[]);
    read(&valid);
    for (text, expected) in [
        ("[]".into(), "not a layout"),
        ("{}".into(), "missing field `layout`"),
        (
            r#"{ "layout": { "fingers": "a" } }"#.into(),
            "expected a sequence at line 1 column 28",
        ),
        (
            r#"{ "layout": { "fingers": [1] } }"#.into(),
            "expected a string",
        ),
        ("[".repeat(100_000), "not a layout"),
        (empty, "no keys"),
        (r#"{ "layout": {} }"#.into(), "no keys"),
        (
            valid.replace("a b", "a bc"),
            "can't read the key 'bc' in row 1",
        ),
        (
            valid.replace("a b", "(a b"),
            "can't read the key '(a b' in row 1",
        ),
        (valid.replace("a b", "(a (b c))"), "can't read the key"),
        (valid.replace("a b", "()"), "can't read the key '()'"),
        (valid.replace("a b", "a \u{a0}"), "can't read the key"),
        (valid.replace("0 1 2", "0"), "row 1 has 2 keys, but"),
        (
            valid.replace("0 1 2", "0 1 10"),
            "'10' in row 1 of the fingermap",
        ),
        (valid.replace("[0,0,0]", "[0]"), "a number for every row"),
        (
            valid.replace("true", "false").replace("[0,0,0]", "[0]"),
            "a number for every column",
        ),
        (valid.replace("[0,0,0]", "[1e999]"), "not a layout"),
    ] {
        // Removing everything after the first finger leaves too few of them
        let text = if expected.starts_with("row 1 has") {
            text.replace("0 3 3 6 6 7 8 9", "0")
        } else {
            text
        };
        let error = error(&text);
        assert!(error.contains(expected), "{expected} is not in: {error}");
    }

    assert!(import("", Format::Kanata).is_err());
}

#[test]
fn huge_files_are_read() {
    let chars = (0x4e00..0x9000)
        .filter_map(char::from_u32)
        .collect::<Vec<_>>();
    let row = chars.iter().map(|c| format!("{c} ")).collect::<String>();
    // Every key types the next one, so nothing trades places until the last one
    let rules = chars
        .windows(2)
        .map(|pair| (format!("a{}", pair[0]), format!("a{}", pair[1])));
    let rules = rules.collect::<Vec<_>>();
    let rules = rules
        .iter()
        .map(|(i, o)| (i.as_str(), o.as_str()))
        .collect::<Vec<_>>();

    let text = file([&row, &"skip ".repeat(100_000), "a"], &rules);
    let text = text.replacen("0 1 2 3 3 6 6 7 8 9", &"0 ".repeat(chars.len()), 1);
    let import = read(&text);
    assert_eq!(import.dof.main_layer().keys().count(), chars.len() + 2);
    assert_eq!(import.lost.len(), 1);
}

fn go(args: &[&str]) -> String {
    let output = Command::new("go")
        .args(args)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mana2"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    String::from_utf8(output.stdout).unwrap()
}

/// Loads files with mana2's own code, see tests/mana2.
fn load_with_mana2(dir: &str, files: impl Iterator<Item = (String, String)>) {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let paths = files.map(|(name, text)| {
        let path = dir.join(name).with_extension("jsonc");
        std::fs::write(&path, text).unwrap();
        path.into_os_string().into_string().unwrap()
    });

    let paths = paths.collect::<Vec<_>>();
    let args = ["run", "."]
        .into_iter()
        .chain(paths.iter().map(String::as_str));
    go(&args.collect::<Vec<_>>());
}

#[test]
#[ignore = "needs go"]
fn mana2_can_load_exports() {
    let files = EXAMPLES.map(|(name, dof)| (name.into(), mana2(dof).text));
    load_with_mana2("exports", files.into_iter());
}

#[test]
#[ignore = "needs go"]
fn layouts_of_mana2_can_be_read_and_written() {
    let dir = go(&["list", "-f", "{{.Dir}}", "-m", "codeberg.org/zakkkk/mana2"]);
    let layouts = std::path::Path::new(dir.trim()).join("data/layouts");
    let files = std::fs::read_dir(layouts).unwrap().map(|entry| {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let dof = read(&std::fs::read_to_string(path).unwrap()).dof;

        let text = export(&dof, Format::Mana2, &Options::default())
            .unwrap()
            .text;
        assert_types_the_same(&dof, &read(&text).dof, &name);
        (name, text)
    });

    let files = files.collect::<Vec<_>>();
    assert!(files.len() > 70, "only {} layouts", files.len());
    load_with_mana2("mana2_layouts", files.into_iter());
}
