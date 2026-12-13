//! Generates the built-in theme table from `themes/*.conf`.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("themes");
    println!("cargo:rerun-if-changed={}", dir.display());

    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(&dir).expect("the themes directory exists") {
        let path = entry.expect("theme entry").path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("conf") {
            continue;
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("theme file name")
            .to_owned();
        files.push((name, path));
    }
    files.sort();

    let mut out = String::from(
        "/// The built-in catalog: theme name and file text.\npub(crate) const FILES: &[(&str, &str)] = &[\n",
    );
    for (name, path) in &files {
        let path = path.display().to_string().replace('\\', "/");
        writeln!(out, "    ({name:?}, include_str!({path:?})),").expect("write table");
    }
    out.push_str("];\n");

    let out_path = Path::new(&std::env::var("OUT_DIR").expect("OUT_DIR")).join("builtin_themes.rs");
    std::fs::write(out_path, out).expect("write builtin_themes.rs");
}
