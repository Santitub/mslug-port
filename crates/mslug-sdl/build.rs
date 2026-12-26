//! Puts the icon in the Windows executable. Without a resource compiler
//! (`windres` with MinGW, `rc` with MSVC) the program is built without an icon.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if let Err(e) = embed_resource::compile("assets/icon.rc", embed_resource::NONE).manifest_optional() {
        println!("cargo:warning=the .exe has no icon: {e}");
    }
}
