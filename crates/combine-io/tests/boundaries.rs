use std::process::Command;

#[test]
fn combine_io_has_no_gui_dependencies() {
    let output = Command::new("cargo")
        .args(["tree", "-p", "combine-io", "-e", "normal"])
        .output()
        .expect("failed to run cargo tree");
    assert!(
        output.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let tree = String::from_utf8_lossy(&output.stdout);
    for forbidden in ["egui", "eframe"] {
        assert!(
            !tree.contains(forbidden),
            "combine-io must not depend on `{forbidden}`:\n{tree}"
        );
    }
}
