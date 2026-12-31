use std::process::Command;

use libdof::Dof;

fn dof_convert(args: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_dof-convert"))
        .args(args)
        .output()
        .unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    (output.status.success(), stderr)
}

#[test]
fn formats_follow_from_the_file_names() {
    let opal = concat!(env!("CARGO_MANIFEST_DIR"), "/../../example_dofs/opal.dof");
    let path = |name: &str| format!("{}/{name}", env!("CARGO_TARGET_TMPDIR"));
    let [jsonc, text, dof] = ["my opal.jsonc", "opal.txt", "opal.dof"].map(path);

    // They can be left from an earlier run
    let force = |args: &[&str]| dof_convert(&[args, &["--force"]].concat());

    assert_eq!(force(&[opal, &jsonc]), (true, String::new()));
    assert_eq!(force(&[&jsonc, &dof]), (true, String::new()));
    let read = std::fs::read_to_string(&dof).unwrap();
    assert_eq!(
        serde_json::from_str::<Dof>(&read).unwrap().name(),
        "my opal"
    );

    let (success, error) = dof_convert(&[&jsonc, &text]);
    assert!(!success && error.contains("--to"), "{error}");
    assert!(force(&[&jsonc, &text, "--to", "akl"]).0);
    let (success, error) = dof_convert(&[&text, &dof]);
    assert!(!success && error.contains("--from"), "{error}");
    assert!(force(&["--from", "mana2", &text, &dof]).0);
    assert!(force(&[&dof, &text, "--from", "DOF", "--to", "Dof"]).0);
    let (success, error) = force(&[&dof, &text, "--to", "qwerty"]);
    assert!(!success && error.contains("dof, mana2"), "{error}");

    let (success, error) = dof_convert(&["layout.kbd", &dof]);
    assert!(!success && error.contains("layout.kbd"), "{error}");
}

#[test]
fn existing_files_are_only_replaced_with_force() {
    let path = concat!(env!("CARGO_TARGET_TMPDIR"), "/existing.dof");
    let opal = concat!(env!("CARGO_MANIFEST_DIR"), "/../../example_dofs/opal.dof");
    std::fs::copy(opal, path).unwrap();
    let before = std::fs::read_to_string(path).unwrap();

    // Also if it's the input
    for input in [opal, path] {
        let (success, error) = dof_convert(&[input, path]);
        assert!(!success && error.contains("--force"), "{error}");
        assert_eq!(std::fs::read_to_string(path).unwrap(), before);
    }

    assert!(dof_convert(&["-f", path, path]).0);
    assert_ne!(std::fs::read_to_string(path).unwrap(), before);
}
