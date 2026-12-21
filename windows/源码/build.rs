// 把 res/app.ico（电视图标）和版本信息塞进 exe。
// 只依赖 Windows SDK 自带的 rc.exe，不引入额外的构建依赖；找不到 rc.exe 就跳过，
// 仍然能编译出一个没有图标的 exe（不阻塞构建）。
use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if let Ok(p) = env::var("RC_EXE") {
        let p = PathBuf::from(p);
        if p.exists() {
            return Some(p);
        }
    }
    if let Ok(path) = env::var("PATH") {
        for d in env::split_paths(&path) {
            let c = d.join("rc.exe");
            if c.exists() {
                return Some(c);
            }
        }
    }
    // 常见 SDK 目录里挑最新版本
    let root = PathBuf::from(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut best: Option<(String, PathBuf)> = None;
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            let c = e.path().join("x64").join("rc.exe");
            if c.exists() {
                let name = e.file_name().to_string_lossy().to_string();
                let newer = best.as_ref().map(|(n, _)| name > *n).unwrap_or(true);
                if newer {
                    best = Some((name, c));
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

fn main() {
    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.ico");
    println!("cargo:rerun-if-env-changed=RC_EXE");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=没找到 rc.exe（Windows SDK），跳过图标资源");
        return;
    };
    let out = PathBuf::from(env::var("OUT_DIR").unwrap()).join("app.res");
    let status = Command::new(&rc)
        .arg("/nologo")
        .arg(format!("/fo{}", out.display()))
        .arg("res/app.rc")
        .status();
    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", out.display());
        }
        Ok(s) => println!("cargo:warning=rc.exe 退出码 {s}，跳过图标资源"),
        Err(e) => println!("cargo:warning=调用 rc.exe 失败：{e}，跳过图标资源"),
    }
}
