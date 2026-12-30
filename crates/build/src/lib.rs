//! One build recipe for local deploys and the isolated build service.
//! The caller supplies the process runner (interactive CLI or supervised child).
use anyhow::{Context, Result, bail};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn package_manager(dir: &Path) -> &'static str {
    for (file, manager) in [
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("bun.lockb", "bun"),
        ("bun.lock", "bun"),
    ] {
        if dir.join(file).is_file() {
            return manager;
        }
    }
    "npm"
}

pub fn build_front_end(
    dir: &Path,
    base: &str,
    mut run: impl FnMut(&mut Command) -> Result<()>,
) -> Result<()> {
    let file = dir.join("package.json");
    if !file.is_file() {
        return Ok(());
    }
    let package: serde_json::Value = serde_json::from_slice(&std::fs::read(&file)?)
        .with_context(|| format!("could not read {}", file.display()))?;
    if package["scripts"]["build"].is_null() {
        return Ok(());
    }
    let manager = package_manager(dir);
    let mut command = |args: &[&str]| {
        run(Command::new(manager)
            .args(args)
            .current_dir(dir)
            .env("TOOLSITE_BASE_PATH", base))
    };
    if !dir.join("node_modules").exists() {
        command(&["install"]).with_context(|| format!("{manager} install failed"))?;
    }
    command(&["run", "build"]).context("the project's build failed")
}

pub fn build_handler(
    dir: &Path,
    base: &str,
    mut run: impl FnMut(&mut Command) -> Result<()>,
) -> Result<Option<PathBuf>> {
    let prebuilt = dir.join("handler.wasm");
    if prebuilt.is_file() {
        return Ok(Some(prebuilt));
    }
    let manifest = dir.join("handler/Cargo.toml");
    if !manifest.is_file() {
        return Ok(None);
    }
    run(Command::new("cargo")
        .args([
            "build",
            "--release",
            "--target",
            "wasm32-wasip2",
            "--manifest-path",
        ])
        .arg(&manifest)
        .env("TOOLSITE_BASE_PATH", base))
    .context("handler build failed")?;
    let out = dir.join("handler/target/wasm32-wasip2/release");
    let wasm = std::fs::read_dir(&out)
        .with_context(|| format!("no build output in {}", out.display()))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| path.extension().is_some_and(|ext| ext == "wasm"))
        .context("handler built but produced no .wasm")?;
    Ok(Some(wasm))
}

pub fn web_root(dir: &Path) -> Result<PathBuf> {
    for name in ["dist", "build", "public"] {
        let path = dir.join(name);
        if path.join("index.html").is_file() {
            return Ok(path);
        }
    }
    if dir.join("package.json").is_file() {
        bail!(
            "{} has a package.json but produced no dist/, build/ or public/ with index.html. Check the build script.",
            dir.display()
        );
    }
    if dir.join("index.html").is_file() {
        return Ok(dir.to_owned());
    }
    bail!(
        "no index.html in {}, dist/, build/ or public/ — build first, or pass a directory",
        dir.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lockfiles_and_recipe() {
        let dir = std::env::temp_dir().join(format!("toolsite-recipe-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        assert_eq!(package_manager(&dir), "npm");
        for (lock, pm) in [
            ("bun.lock", "bun"),
            ("bun.lockb", "bun"),
            ("pnpm-lock.yaml", "pnpm"),
            ("yarn.lock", "yarn"),
        ] {
            std::fs::write(dir.join(lock), "").unwrap();
            assert_eq!(package_manager(&dir), pm);
            std::fs::remove_file(dir.join(lock)).unwrap();
        }
        std::fs::write(
            dir.join("package.json"),
            r#"{"scripts":{"build":"fixture"}}"#,
        )
        .unwrap();
        let mut calls = Vec::new();
        build_front_end(&dir, "/p/test/", |cmd| {
            assert_eq!(cmd.get_envs().next().unwrap().1.unwrap(), "/p/test/");
            calls.push(cmd.get_args().map(|s| s.to_owned()).collect::<Vec<_>>());
            Ok(())
        })
        .unwrap();
        assert_eq!(calls[0], ["install"]);
        assert_eq!(calls[1], ["run", "build"]);
        assert!(web_root(&dir).is_err());
        std::fs::create_dir(dir.join("dist")).unwrap();
        std::fs::write(dir.join("dist/index.html"), "fixture").unwrap();
        assert_eq!(web_root(&dir).unwrap(), dir.join("dist"));
        std::fs::write(dir.join("handler.wasm"), "fixture").unwrap();
        assert_eq!(
            build_handler(&dir, "/", |_| unreachable!())
                .unwrap()
                .unwrap(),
            dir.join("handler.wasm")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
