use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn find_windows_rc() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };
    let roots = [
        env::var_os("ProgramFiles(x86)").map(PathBuf::from),
        env::var_os("ProgramFiles").map(PathBuf::from),
    ];
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots.into_iter().flatten() {
        let bin_dir = root.join("Windows Kits").join("10").join("bin");
        let Ok(entries) = fs::read_dir(&bin_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let candidate = entry.path().join(arch).join("rc.exe");
            if candidate.is_file() {
                found.push(candidate);
            }
        }
        let direct = bin_dir.join(arch).join("rc.exe");
        if direct.is_file() {
            found.push(direct);
        }
    }
    found.sort();
    found.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=assets/app.manifest");
    println!("cargo:rerun-if-changed=assets/cat.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let manifest_src = manifest_dir.join("assets").join("app.manifest");
    let manifest_dst = out_dir.join("app.manifest");
    let _ = fs::copy(&manifest_src, &manifest_dst);

    let mut rc = String::from("1 24 \"app.manifest\"\n");
    let ico_src = manifest_dir.join("assets").join("cat.ico");
    if ico_src.exists() {
        let ico_dst = out_dir.join("cat.ico");
        if fs::copy(&ico_src, &ico_dst).is_ok() {
            rc.push_str("1 ICON \"cat.ico\"\n");
        }
    }

    let rc_path = out_dir.join("app.rc");
    let res_path = out_dir.join("app.res");
    fs::write(&rc_path, rc).expect("failed to write app.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let candidates = ["x86_64-w64-mingw32-windres", "windres"];
        for tool in candidates {
            let status = Command::new(tool)
                .args([
                    "-I",
                    out_dir.to_str().unwrap(),
                    rc_path.to_str().unwrap(),
                    "-O",
                    "coff",
                    "-o",
                    res_path.to_str().unwrap(),
                ])
                .status();
            if let Ok(s) = status {
                if s.success() {
                    println!("cargo:rustc-link-arg={}", res_path.display());
                    return;
                }
            }
        }
        println!("cargo:warning=windres not found; building without embedded manifest/icon resource");
    } else if target_env == "msvc" {
        if let Some(rc_exe) = find_windows_rc() {
            let status = Command::new(&rc_exe)
                .args([
                    "/nologo",
                    "/fo",
                    res_path.to_str().unwrap(),
                    rc_path.to_str().unwrap(),
                ])
                .status();
            if let Ok(s) = status {
                if s.success() {
                    println!("cargo:rustc-link-arg={}", res_path.display());
                    return;
                }
            }
        }
        println!("cargo:warning=rc.exe not found; building without embedded manifest/icon resource");
    }
}
