use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_embedded_dist)");
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=web/dist/index.html");
    println!("cargo:rerun-if-changed=web/dist/assets/app.js");
    println!("cargo:rerun-if-changed=web/dist/assets/index.css");

    if Path::new("web/dist/index.html").is_file() {
        println!("cargo:rustc-cfg=has_embedded_dist");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        copy_webview2_loader();
    }
}

fn copy_webview2_loader() {
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let out_path = PathBuf::from(out_dir);
    let Some(build_dir) = out_path.parent().and_then(|p| p.parent()) else {
        return;
    };
    let Some(profile_dir) = build_dir.parent() else {
        return;
    };
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => return,
    };

    let Ok(entries) = fs::read_dir(build_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("webview2-com-sys-") {
            continue;
        }
        let dll = entry.path().join("out").join(arch).join("WebView2Loader.dll");
        if dll.is_file() {
            let dst = profile_dir.join("WebView2Loader.dll");
            let _ = fs::copy(&dll, &dst);
            let deps_dir = profile_dir.join("deps");
            if deps_dir.is_dir() {
                let _ = fs::copy(&dll, deps_dir.join("WebView2Loader.dll"));
            }
            break;
        }
    }
}
