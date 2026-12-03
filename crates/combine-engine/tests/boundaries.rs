use std::process::Command;

#[test]
fn combine_engine_has_no_forbidden_dependencies() {
    let output = Command::new("cargo")
        .args(["tree", "-p", "combine-engine", "-e", "normal"])
        .output()
        .expect("failed to run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let tree = String::from_utf8_lossy(&output.stdout);
    for forbidden in ["egui", "eframe", "cpal", "windows-sys", "ort"] {
        assert!(
            !tree.contains(forbidden),
            "combine-engine must not depend on `{forbidden}`:\n{tree}"
        );
    }
}
