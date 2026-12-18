use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo::rustc-check-cfg=cfg(has_embedded_dist)");
    println!("cargo::rustc-check-cfg=cfg(has_embedded_webview2_loader)");
    println!("cargo:rerun-if-changed=web/dist");
    println!("cargo:rerun-if-changed=web/dist/index.html");
    println!("cargo:rerun-if-changed=web/dist/assets/app.js");
    println!("cargo:rerun-if-changed=web/dist/assets/index.css");

    if Path::new("web/dist/index.html").is_file() {
        println!("cargo:rustc-cfg=has_embedded_dist");
    }

    if env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/app.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        compile_windows_icon_resource();

        if copy_webview2_loader() {
            println!("cargo:rustc-cfg=has_embedded_webview2_loader");
            match env::var("CARGO_CFG_TARGET_ENV").as_deref() {
                Ok("msvc") => {
                    println!("cargo:rustc-link-lib=delayimp");
                    println!("cargo:rustc-link-arg=/DELAYLOAD:WebView2Loader.dll");
                }
                Ok("gnu") => {
                    println!("cargo:rustc-link-lib=delayimp");
                    println!("cargo:rustc-link-arg=-Wl,--delayload=WebView2Loader.dll");
                }
                _ => {}
            }
        }
    }
}

fn compile_windows_icon_resource() {
    let rc_path = Path::new("assets/app.rc");
    let ico_path = Path::new("assets/icon.ico");
    if !rc_path.is_file() || !ico_path.is_file() {
        return;
    }
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return;
    };
    let out_res = PathBuf::from(&out_dir).join("ryzex_app_res.o");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        for tool in ["x86_64-w64-mingw32-windres", "windres"] {
            if let Ok(status) = std::process::Command::new(tool)
                .args(["-O", "coff", "-I", "assets", "-i"])
                .arg(rc_path)
                .arg("-o")
                .arg(&out_res)
                .status()
            {
                if status.success() && out_res.is_file() {
                    println!("cargo:rustc-link-arg-bin=ryzex-dex-ai={}", out_res.display());
                    return;
                }
            }
        }
    } else if target_env == "msvc" {
        for tool in ["llvm-rc", "rc"] {
            let out_msvc_res = PathBuf::from(&out_dir).join("ryzex_app_res.res");
            if let Ok(status) = std::process::Command::new(tool)
                .args(["/I", "assets", "/FO"])
                .arg(&out_msvc_res)
                .arg(rc_path)
                .status()
            {
                if status.success() && out_msvc_res.is_file() {
                    println!(
                        "cargo:rustc-link-arg-bin=ryzex-dex-ai={}",
                        out_msvc_res.display()
                    );
                    return;
                }
            }
        }
    }
}

fn copy_webview2_loader() -> bool {
    let Ok(out_dir) = env::var("OUT_DIR") else {
        return false;
    };
    let out_path = PathBuf::from(&out_dir);
    let Some(build_dir) = out_path.parent().and_then(|p| p.parent()) else {
        return false;
    };
    let Some(profile_dir) = build_dir.parent() else {
        return false;
    };
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86_64") => "x64",
        Ok("aarch64") => "arm64",
        Ok("x86") => "x86",
        _ => return false,
    };

    let Ok(entries) = fs::read_dir(build_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("webview2-com-sys-") {
            continue;
        }
        let dll = entry.path().join("out").join(arch).join("WebView2Loader.dll");
        if dll.is_file() {
            let embedded_dst = out_path.join("WebView2Loader.dll");
            let copied_out = fs::copy(&dll, &embedded_dst).is_ok();
            let dst = profile_dir.join("WebView2Loader.dll");
            let _ = fs::copy(&dll, &dst);
            let deps_dir = profile_dir.join("deps");
            if deps_dir.is_dir() {
                let _ = fs::copy(&dll, deps_dir.join("WebView2Loader.dll"));
            }
            return copied_out;
        }
    }
    false
}
