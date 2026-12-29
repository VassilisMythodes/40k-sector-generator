//! Embeds every file of `presets/` as `FILES: &[(path, text)]`.
use std::{env, fs, path::Path};

fn walk(dir: &Path, prefix: &str, out: &mut String) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = format!("{prefix}{}", path.file_name().unwrap().to_str().unwrap());
        if path.is_dir() {
            walk(&path, &format!("{name}/"), out);
        } else {
            out.push_str(&format!("({name:?}, include_str!({path:?})),\n"));
        }
    }
}

fn main() {
    println!("cargo:rerun-if-changed=../presets");
    let presets = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap()).join("../presets");
    let mut out = String::from("static FILES: &[(&str, &str)] = &[\n");
    walk(&presets, "", &mut out);
    out.push_str("];\n");
    fs::write(format!("{}/presets.rs", env::var("OUT_DIR").unwrap()), out).unwrap();
}
