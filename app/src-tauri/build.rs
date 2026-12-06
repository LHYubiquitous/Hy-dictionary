fn main() {
    #[cfg(target_os = "macos")]
    compile_macos_vision_ocr();
    tauri_build::build()
}

#[cfg(target_os = "macos")]
fn compile_macos_vision_ocr() {
    use std::path::PathBuf;
    use std::process::Command;

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }

    println!("cargo:rerun-if-changed=src/macos_vision_ocr.m");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let obj_path = out_dir.join("macos_vision_ocr.o");
    let lib_path = out_dir.join("libhy_macos_vision_ocr.a");

    let mut clang = Command::new("clang");
    clang.args(["-fobjc-arc", "-O2", "-c", "src/macos_vision_ocr.m", "-o"]);
    clang.arg(&obj_path);

    // Match Rust target architecture when cross-compiling (e.g. x86_64 vs arm64 on macOS)
    if let Ok(arch) = std::env::var("CARGO_CFG_TARGET_ARCH") {
        let clang_arch = match arch.as_str() {
            "aarch64" => Some("arm64"),
            "x86_64" => Some("x86_64"),
            _ => None,
        };
        if let Some(a) = clang_arch {
            clang.args(["-arch", a]);
        }
    }

    let status = clang
        .status()
        .expect("failed to invoke clang for macos_vision_ocr.m");
    assert!(status.success(), "clang failed compiling macos_vision_ocr.m");

    let ar_status = Command::new("ar")
        .arg("crs")
        .arg(&lib_path)
        .arg(&obj_path)
        .status()
        .expect("failed to invoke ar for libhy_macos_vision_ocr.a");
    assert!(
        ar_status.success(),
        "ar failed archiving libhy_macos_vision_ocr.a"
    );

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=hy_macos_vision_ocr");
    println!("cargo:rustc-link-lib=framework=Vision");
    println!("cargo:rustc-link-lib=framework=Foundation");
    println!("cargo:rustc-link-lib=framework=ImageIO");
    println!("cargo:rustc-link-lib=framework=CoreGraphics");
}
