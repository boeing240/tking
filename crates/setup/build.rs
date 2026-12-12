use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=TKING_SETUP_PAYLOAD");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set")).join("payload.rs");
    let mut entries = Vec::new();
    if let Some(dir) = env::var_os("TKING_SETUP_PAYLOAD") {
        let dir = PathBuf::from(dir);
        println!("cargo:rerun-if-changed={}", dir.display());
        collect(&dir, &dir, &mut entries);
    }

    let mut code = String::from("pub const FILES: &[(&str, &[u8])] = &[\n");
    for (name, path) in &entries {
        let path = path.to_string_lossy();
        code.push_str(&format!("    ({name:?}, include_bytes!({path:?})),\n"));
    }
    code.push_str("];\n");
    fs::write(&out, code).expect("write payload.rs");
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("read the payload directory")
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect(root, &path, out);
        } else {
            let name = path
                .strip_prefix(root)
                .expect("payload entry is under the root")
                .to_string_lossy()
                .replace('\\', "/");
            out.push((name, path));
        }
    }
}
