use std::fs;
use std::path::Path;

const FORBIDDEN: &[&str] = &["egui", "eframe", "cpal", "windows-sys", "ort::", "cfg(windows)"];

fn check_dir(dir: &Path) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            check_dir(&path);
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read rs");
            for (line_no, line) in content.lines().enumerate() {
                let trimmed = line.trim();
                if trimmed.starts_with("//") {
                    continue;
                }
                for &needle in FORBIDDEN {
                    assert!(
                        !line.contains(needle),
                        "forbidden `{needle}` found in {}:{}: {line}",
                        path.display(),
                        line_no + 1
                    );
                }
            }
        }
    }
}

#[test]
fn boundary_gate_enforces_zero_forbidden_refs() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let cargo_toml = fs::read_to_string(manifest_dir.join("Cargo.toml")).expect("Cargo.toml");
    for &needle in FORBIDDEN {
        assert!(
            !cargo_toml.contains(needle),
            "forbidden `{needle}` found in Cargo.toml"
        );
    }
    check_dir(&manifest_dir.join("src"));
}
