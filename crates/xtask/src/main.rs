//! `cargo android [--release]`: builds the native library and the APK with
//! `build.sh` (at the project root).

use std::path::Path;
use std::process::{exit, Command};

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let status = Command::new(root.join("build.sh")).args(std::env::args().skip(1)).current_dir(&root).status();
    match status {
        Ok(s) => exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("cannot run build.sh: {e}");
            exit(1);
        }
    }
}
