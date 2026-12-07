//! Version the native Markdown renderer with the sources that define its output.
//!
//! Artifacts store this fingerprint, and the persisted render worker reports it
//! in its handshake. It must therefore change whenever rendering behavior can
//! change, and only then. The algorithm is intentionally simple and documented
//! so the release tooling can assert the packaged value equals
//! `sloray render-worker --print-version`.

use std::{
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};

const FILES: &[&str] = &[
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "crates/content/Cargo.toml",
    "crates/content/src/comment_markdown.rs",
];

const DIRS: &[&str] = &[
    "crates/content/src/render",
    "crates/content/src/rich_render",
];

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let root = manifest
        .parent()
        .and_then(Path::parent)
        .expect("workspace root");

    let mut inputs = Vec::new();
    for relative in FILES {
        let path = root.join(relative);
        if path.is_file() {
            inputs.push(path);
        }
    }
    for dir in DIRS {
        let path = root.join(dir);
        if path.is_dir() {
            collect(&path, &mut inputs);
        }
    }
    inputs.sort();
    inputs.dedup();

    let mut hash = Sha256::new();
    for path in &inputs {
        let relative = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = fs::read(path).unwrap_or_else(|error| {
            panic!("cannot read renderer input {}: {error}", path.display())
        });
        hash.update(relative.as_bytes());
        hash.update([0]);
        hash.update(&bytes);
        hash.update([0]);
    }
    let mut fingerprint = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(fingerprint, "{byte:02x}").expect("hex");
    }
    println!("cargo:rustc-env=SLORAY_RENDERER_FINGERPRINT={fingerprint}");
    // `rerun-if-changed` paths are resolved relative to this crate, while
    // FILES/DIRS are workspace-relative: print absolute paths so a new file in
    // either renderer directory actually triggers a rebuild.
    println!(
        "cargo:rerun-if-changed={}",
        manifest.join("build.rs").display()
    );
    for relative in FILES {
        println!("cargo:rerun-if-changed={}", root.join(relative).display());
    }
    for relative in DIRS {
        println!("cargo:rerun-if-changed={}", root.join(relative).display());
    }
}

fn collect(dir: &Path, inputs: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, inputs);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            inputs.push(path);
        }
    }
}
