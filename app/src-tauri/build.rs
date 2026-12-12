fn main() {
    #[cfg(target_os = "macos")]
    {
        compile_apple_vision_ocr();
        compile_ios_system_translation();
    }
    tauri_build::build()
}

#[cfg(target_os = "macos")]
fn compile_ios_system_translation() {
    use std::path::PathBuf;
    use std::process::Command;

    if std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default() != "ios" {
        return;
    }
    println!("cargo:rerun-if-changed=src/ios_system_translation.swift");
    let target = std::env::var("TARGET").expect("TARGET missing");
    let simulator = target.contains("sim");
    let sdk = if simulator { "iphonesimulator" } else { "iphoneos" };
    let triple = if simulator {
        "arm64-apple-ios15.0-simulator"
    } else {
        "arm64-apple-ios15.0"
    };
    let sdk_output = Command::new("xcrun")
        .args(["--sdk", sdk, "--show-sdk-path"])
        .output()
        .expect("failed to resolve iOS SDK");
    assert!(sdk_output.status.success(), "iOS SDK unavailable");
    let sdk_path = String::from_utf8_lossy(&sdk_output.stdout).trim().to_owned();
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let object = out_dir.join("ios_system_translation.o");
    let library = out_dir.join("libhy_ios_system_translation.a");
    let status = Command::new("xcrun")
        .args([
            "--sdk", sdk, "swiftc", "-swift-version", "5", "-parse-as-library",
            "-emit-object", "-target", triple, "-sdk", &sdk_path,
            "src/ios_system_translation.swift", "-o",
        ])
        .arg(&object)
        .status()
        .expect("failed to invoke Swift compiler");
    assert!(status.success(), "Swift iOS translation bridge failed to compile");
    let archive_status = Command::new("ar")
        .arg("crs")
        .arg(&library)
        .arg(&object)
        .status()
        .expect("failed to archive Swift translation bridge");
    assert!(archive_status.success(), "Swift translation bridge archive failed");
    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=hy_ios_system_translation");
    println!("cargo:rustc-link-lib=framework=Foundation");
}

#[cfg(target_os = "macos")]
fn compile_apple_vision_ocr() {
    use std::path::PathBuf;
    use std::process::Command;

    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "macos" && target_os != "ios" {
        return;
    }

    println!("cargo:rerun-if-changed=src/macos_vision_ocr.m");

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR missing"));
    let obj_path = out_dir.join("macos_vision_ocr.o");
    let lib_path = out_dir.join("libhy_macos_vision_ocr.a");

    let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
    let clang_arch = match target_arch.as_str() {
        "aarch64" => Some("arm64"),
        "x86_64" => Some("x86_64"),
        _ => None,
    };

    let mut clang = if target_os == "ios" {
        let triple = std::env::var("TARGET").unwrap_or_default();
        let is_sim = triple.contains("sim") || target_arch == "x86_64";
        let sdk_name = if is_sim { "iphonesimulator" } else { "iphoneos" };
        let sdk_out = Command::new("xcrun")
            .args(["--sdk", sdk_name, "--show-sdk-path"])
            .output()
            .expect("failed to resolve iOS SDK via xcrun");
        assert!(sdk_out.status.success(), "xcrun --sdk {sdk_name} failed");
        let sdk_path = String::from_utf8_lossy(&sdk_out.stdout).trim().to_owned();

        let mut cmd = Command::new("xcrun");
        cmd.args(["--sdk", sdk_name, "clang", "-fobjc-arc", "-O2", "-isysroot", &sdk_path]);
        // Clang modules embed LC_LINKER_OPTION autolink entries (-framework Vision, ImageIO, ...)
        // in the object file. Cargo's `rustc-link-lib=framework=...` does not propagate through the
        // static lib into the final Xcode link step, so autolink is what resolves Vision symbols on iOS.
        let module_cache = out_dir.join("clang-module-cache");
        cmd.arg("-fmodules").arg("-fautolink");
        cmd.arg(format!("-fmodules-cache-path={}", module_cache.display()));
        if is_sim {
            cmd.arg("-mios-simulator-version-min=15.0");
        } else {
            cmd.arg("-miphoneos-version-min=15.0");
        }
        cmd
    } else {
        let mut cmd = Command::new("clang");
        cmd.args(["-fobjc-arc", "-O2"]);
        cmd
    };

    if let Some(a) = clang_arch {
        clang.args(["-arch", a]);
    }
    clang.args(["-c", "src/macos_vision_ocr.m", "-o"]);
    clang.arg(&obj_path);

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
