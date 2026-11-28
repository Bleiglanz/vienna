use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for dir in ["frontend/dist", "baked"] {
        let p = root.join(dir);
        // Ignore errors: a read-only checkout simply keeps what exists.
        let _ = std::fs::create_dir_all(&p);
        println!("cargo:rerun-if-changed={}", p.display());
    }
}
