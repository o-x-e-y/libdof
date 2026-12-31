use std::process::Command;

use dof_convert::{Export, Format, export};
use serde_json::{Value, json};

const EXAMPLES: [(&str, &str); 10] = [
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
];

const TWO_SPACES: &str = r#"{
    "name": "Two spaces",
    "board": "ansi",
    "layers": { "main": ["a b spc", "c", "~ ~ ~ spc"] },
    "fingering": ["0 1 3", "0", "0 0 4 5"]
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
    export(&serde_json::from_str(dof).unwrap(), Format::Mana2).unwrap()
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

/// Loads the exports with mana2's own code, see tests/mana2.
#[test]
#[ignore = "needs go"]
fn mana2_can_load_exports() {
    let dir = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let paths = EXAMPLES.map(|(name, dof)| {
        let path = dir.join(name).with_extension("jsonc");
        std::fs::write(&path, mana2(dof).text).unwrap();
        path
    });

    let output = Command::new("go")
        .args(["run", "."])
        .args(paths)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mana2"))
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
}
