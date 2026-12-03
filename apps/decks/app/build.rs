// Builds the C++ time stretcher used for key lock: Signalsmith Stretch (MIT) with a small C
// interface (third_party/signalsmith/hv_stretch.cpp). Needs a C++ compiler (g++ on windows-gnu).

fn main() {
    let dir = "third_party/signalsmith";
    cc::Build::new()
        .cpp(true)
        .std("c++14")
        .file(format!("{dir}/hv_stretch.cpp"))
        .include(dir)
        .opt_level(3)
        .flag_if_supported("-fno-math-errno")
        .warnings(false)
        .compile("hv_stretch");
    println!("cargo:rerun-if-changed={dir}");

    // HV-103: Rubber Band R3 (GPL, third_party/rubberband/VENDORED.md), the other key lock engine
    let rb = "third_party/rubberband";
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .file(format!("{rb}/single/RubberBandSingle.cpp"))
        .file(format!("{rb}/hv_rb.cpp"))
        .include(rb)
        .opt_level(2)
        .flag_if_supported("-fno-math-errno")
        .warnings(false)
        .compile("hv_rubberband");
    println!("cargo:rerun-if-changed={rb}");
    // Rubber Band's file calls pull in msvcrt's fstat64, which needs a helper from mingwex that
    // the default link order puts before msvcrt
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        println!("cargo:rustc-link-arg=-lmingwex");
    }

    // HV-060: the ASIO SDK's ASIOGetLatencies and ASIOControlPanel (native/hv_asio.cpp), with the
    // `asio` feature only, from the same SDK folder asio-sys builds from (CPAL_ASIO_DIR, set by
    // tools\asio-probe\build-asio.ps1). Not on docs.rs-style stub builds (DOCS_RS), like asio-sys.
    if std::env::var_os("CARGO_FEATURE_ASIO").is_some() && std::env::var_os("DOCS_RS").is_none() {
        let sdk = std::env::var("CPAL_ASIO_DIR").expect("the asio feature needs CPAL_ASIO_DIR (tools\\asio-probe\\build-asio.ps1)");
        cc::Build::new()
            .cpp(true)
            .file("native/hv_asio.cpp")
            .include(format!("{sdk}/common"))
            .include(format!("{sdk}/host"))
            .include(format!("{sdk}/host/pc"))
            .warnings(false)
            .compile("hv_asio");
        println!("cargo:rerun-if-changed=native/hv_asio.cpp");
        println!("cargo:rerun-if-env-changed=CPAL_ASIO_DIR");
    }

    // the exe's icon (Explorer, taskbar, Start menu): a Windows resource made with MinGW's windres
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
        let ico = format!("{}/assets/harvesta.ico", std::env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
        let rc = out.join("harvesta.rc");
        // HV-175: an explicit asInvoker manifest (RT_MANIFEST = 24, id 1): the exe, which is also Setup, never runs elevated by itself
        let manifest = format!("{}/assets/harvesta.manifest", std::env::var("CARGO_MANIFEST_DIR").unwrap()).replace('\\', "/");
        // HV-175: the VERSIONINFO of the exe (Explorer's Details tab): the product, the version from Cargo.toml, the company and a description.
        // The setup and the uninstaller are this same exe, so all three carry it.
        let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
        let nums: Vec<u32> = ver.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).take(3).filter_map(|s| s.parse().ok()).collect();
        let (a, b, c) = (nums.first().copied().unwrap_or(0), nums.get(1).copied().unwrap_or(0), nums.get(2).copied().unwrap_or(0));
        let versioninfo = format!(
            "1 VERSIONINFO\nFILEVERSION {a},{b},{c},0\nPRODUCTVERSION {a},{b},{c},0\nFILEOS 0x4\nFILETYPE 0x1\nBEGIN\n  BLOCK \"StringFileInfo\"\n  BEGIN\n    BLOCK \"040904B0\"\n    BEGIN\n      VALUE \"CompanyName\", \"Harvesta\"\n      VALUE \"FileDescription\", \"Harvesta: DJ software\"\n      VALUE \"FileVersion\", \"{ver}\"\n      VALUE \"InternalName\", \"harvesta\"\n      VALUE \"OriginalFilename\", \"harvesta.exe\"\n      VALUE \"ProductName\", \"Harvesta\"\n      VALUE \"ProductVersion\", \"{ver}\"\n    END\n  END\n  BLOCK \"VarFileInfo\"\n  BEGIN\n    VALUE \"Translation\", 0x409, 1200\n  END\nEND\n"
        );
        std::fs::write(&rc, format!("1 ICON \"{ico}\"\n1 24 \"{manifest}\"\n{versioninfo}")).unwrap();
        println!("cargo:rerun-if-changed=assets/harvesta.manifest");
        let res = out.join("harvesta-icon.o");
        let made = std::process::Command::new("windres").arg(&rc).args(["-O", "coff", "-o"]).arg(&res).status().map(|s| s.success()).unwrap_or(false);
        if made {
            println!("cargo:rustc-link-arg-bins={}", res.display());
        } else {
            println!("cargo:warning=windres failed or not found: the exe gets no icon");
        }
        println!("cargo:rerun-if-changed=assets/harvesta.ico");
    }

    // the commit the app is built from, shown on the splash screen ("unknown" outside git)
    let git = |args: &[&str]| {
        std::process::Command::new("git").args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    };
    println!("cargo:rustc-env=HARVESTA_COMMIT={}", git(&["rev-parse", "--short", "HEAD"]).unwrap_or_else(|| "unknown".into()));
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={head}");
    }
    if let Some(r) = git(&["symbolic-ref", "-q", "HEAD"]).and_then(|r| git(&["rev-parse", "--git-path", &r])) {
        println!("cargo:rerun-if-changed={r}");
    }
    // HV-151: is any tracked file changed since that commit? "yes" in `--build-info`, the log and About, and
    // tools/release.ps1 refuses a dirty build. Cargo.lock counts: a lockfile change can change the binary, so the
    // release flow commits the lock (the version bump) BEFORE the build. A release build reruns this when any
    // source file changes (a debug build keeps the answer it had: C++ rebuilds are slow).
    let dirty = git(&["status", "--porcelain", "--untracked-files=no"]).map(|s| s.lines().any(|l| !l.trim().is_empty())).unwrap_or(false);
    println!("cargo:rustc-env=HARVESTA_DIRTY={}", if dirty { "yes" } else { "no" });
    if std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rerun-if-changed=src");
        println!("cargo:rerun-if-changed=Cargo.toml");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
