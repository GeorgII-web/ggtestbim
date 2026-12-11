//! Voice: the watch's messages read aloud by the Windows speech synthesizer (SAPI, built into Windows, no
//! download) on its own `voice` thread; a new message cuts off the one being read. Elsewhere, and in a
//! scripted run (`script`), it stays silent.

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;

pub struct VoicePlugin;

impl Plugin for VoicePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Voice::start());
    }
}

/// Speaking rate (SAPI: -10 slow to 10 fast, 0 normal).
#[cfg(windows)]
const RATE: i32 = 1;

/// Sends text to the voice thread.
#[derive(Resource)]
pub(crate) struct Voice(Mutex<mpsc::Sender<String>>);

impl Voice {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel::<String>();
        // A scripted run stays silent: no voice thread, the texts go nowhere.
        if !crate::script::on() {
            let _ = std::thread::Builder::new()
                .name("voice".into())
                .spawn(move || speak_all(rx));
        }
        Voice(Mutex::new(tx))
    }

    /// Reads `text` aloud, cutting off what is being read.
    pub(crate) fn say(&self, text: &str) {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(text.to_string());
        }
    }
}

/// The SAPI voice for this thread (COM set up first), at `RATE`; None without speech on the system.
#[cfg(windows)]
fn make_voice() -> Option<windows::Win32::Media::Speech::ISpVoice> {
    use windows::Win32::Media::Speech::{ISpVoice, SpVoice};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    // SAFETY: COM is set up on this thread before the voice is made; the voice stays on this thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_ALL).ok()?;
        let _ = voice.SetRate(RATE);
        Some(voice)
    }
}

#[cfg(windows)]
fn speak_all(rx: mpsc::Receiver<String>) {
    use windows::Win32::Media::Speech::{SPF_ASYNC, SPF_PURGEBEFORESPEAK};
    use windows::core::PCWSTR;

    let Some(voice) = make_voice() else {
        return;
    };
    for text in rx {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32;
        // SAFETY: `wide` is a NUL-terminated UTF-16 string; SAPI copies it before an async Speak returns.
        unsafe {
            let _ = voice.Speak(PCWSTR(wide.as_ptr()), flags, None);
        }
    }
}

#[cfg(not(windows))]
fn speak_all(rx: mpsc::Receiver<String>) {
    for _ in rx {}
}

#[cfg(test)]
mod tests {
    /// Windows has a speech voice to read the watch (made, not heard).
    #[cfg(windows)]
    #[test]
    fn windows_voice_is_there() {
        assert!(super::make_voice().is_some());
    }
}
