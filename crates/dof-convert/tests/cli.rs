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

    assert_eq!(dof_convert(&[opal, &jsonc]), (true, String::new()));
    assert_eq!(dof_convert(&[&jsonc, &dof]), (true, String::new()));
    let read = std::fs::read_to_string(&dof).unwrap();
    assert_eq!(
        serde_json::from_str::<Dof>(&read).unwrap().name(),
        "my opal"
    );

    let (success, error) = dof_convert(&[&jsonc, &text]);
    assert!(!success && error.contains("--to"), "{error}");
    assert!(dof_convert(&[&jsonc, &text, "--to", "akl"]).0);
    let (success, error) = dof_convert(&[&text, &dof]);
    assert!(!success && error.contains("--from"), "{error}");
    assert!(dof_convert(&["--from", "mana2", &text, &dof]).0);

    let (success, error) = dof_convert(&["layout.kbd", &dof]);
    assert!(!success && error.contains("layout.kbd"), "{error}");
}
