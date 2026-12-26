//! Preview of the filters in the launcher: another process records it
//! (`mslug-sdl --make-preview`) and it is played with
//! [`mslug_core::preview::Player`].

pub use mslug_core::preview::{key, path_near, Clip, Player, H, W};
use std::path::Path;
use std::process::Child;

/// State of the preview in the interface.
pub enum Preview {
    /// Without a ROM: nothing to record from.
    NoRom,
    /// Recording in another process (with the fingerprint of what is being
    /// recorded).
    Recording(Child, String),
    Ready(Player),
    Failed,
}

impl Preview {
    /// Prepares the preview of `rom` and `bios`: the one in the file if it is
    /// theirs, otherwise another process records it.
    pub fn start(clip: &Path, rom: &Path, bios: &Path) -> Preview {
        let key = key(rom, bios);
        if let Ok(c) = Clip::load(clip, &key) {
            return Preview::Ready(Player::new(c));
        }
        let child = std::env::current_exe().and_then(|exe| {
            std::process::Command::new(exe)
                .arg("--rom")
                .arg(rom)
                .arg("--bios")
                .arg(bios)
                .arg("--make-preview")
                .arg(clip)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
        });
        match child {
            Ok(c) => Preview::Recording(c, key),
            Err(e) => {
                eprintln!("preview: cannot start the recording: {e}");
                Preview::Failed
            }
        }
    }

    /// Checks whether the recording has finished.
    pub fn poll(&mut self, clip: &Path) {
        let Preview::Recording(child, key) = self else { return };
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(st)) => {
                *self = match (st.success(), Clip::load(clip, key)) {
                    (true, Ok(c)) => Preview::Ready(Player::new(c)),
                    (_, r) => {
                        eprintln!("preview: the recording failed ({st}; {:?})", r.err());
                        Preview::Failed
                    }
                };
            }
            Err(_) => *self = Preview::Failed,
        }
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        // On exiting (or on changing the ROM) the recording is not left
        // running.
        if let Preview::Recording(child, _) = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
