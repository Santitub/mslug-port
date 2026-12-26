//! Sound output (SDL2, without a window).

use anyhow::{Error, Result};
use sdl2::audio::{AudioQueue, AudioSpecDesired};

pub struct Sound {
    queue: AudioQueue<i16>,
}

/// Queued samples beyond which new ones are dropped (~0.15 s).
const MAX_QUEUED: u32 = 55_555 * 4 * 15 / 100;

impl Sound {
    pub fn open() -> Result<Self> {
        let audio = sdl2::init().and_then(|s| s.audio()).map_err(Error::msg)?;
        let want = AudioSpecDesired { freq: Some(55_555), channels: Some(2), samples: Some(1024) };
        let queue = audio.open_queue(None, &want).map_err(Error::msg)?;
        queue.resume();
        Ok(Sound { queue })
    }

    pub fn push(&self, samples: &[i16]) {
        if self.queue.size() < MAX_QUEUED {
            let _ = self.queue.queue_audio(samples);
        }
    }
}
