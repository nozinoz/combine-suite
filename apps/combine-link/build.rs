fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        let manifest = format!("{manifest_dir}/assets/combine-link.manifest").replace('\\', "/");
        let rc = out.join("combine-link.rc");
        let res = out.join("combine-link-manifest.o");
        std::fs::write(&rc, format!("1 24 \"{manifest}\"\n")).unwrap();
        println!("cargo:rerun-if-changed=assets/combine-link.manifest");
        println!("cargo:rerun-if-changed=build.rs");
        let ok = std::process::Command::new("windres")
            .arg(&rc)
            .args(["-O", "coff", "-o"])
            .arg(&res)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if ok {
            // Embed ComCtl32 v6 manifest on all combine-link targets (bin + integration tests)
            // so TaskDialogIndirect pulled in via workspace feature unification resolves cleanly.
            println!("cargo:rustc-link-arg={}", res.display());
        } else {
            println!("cargo:warning=windres failed or not found: combine-link gets no manifest");
        }
    }
}
