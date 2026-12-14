//! Voice: the watch's messages read aloud by the Windows speech synthesizer (SAPI, built into Windows, no
//! download) on its own `voice` thread; a new message cuts off the one being read. Elsewhere, and in a
//! scripted run (`script`), it stays silent. The voice switch (`Knob::Voice`, in `watch`) stops it from
//! speaking (`hush` cuts off what it reads); its speed is `Knob::VoiceRate` (-5 to 5, +1 as designed), set
//! before each message when it changed.

use std::sync::{Mutex, mpsc};

use bevy::prelude::*;

pub struct VoicePlugin;

impl Plugin for VoicePlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Voice::start());
    }
}

/// Speaking rate as designed (SAPI: -10 slow to 10 fast, 0 normal).
#[cfg(windows)]
const RATE: i32 = 1;

/// Sends text and the speaking rate to the voice thread; an empty text only stops it.
#[derive(Resource)]
pub(crate) struct Voice(Mutex<mpsc::Sender<(String, i32)>>);

impl Voice {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel::<(String, i32)>();
        // A scripted run stays silent: no voice thread, the texts go nowhere.
        if !crate::script::on() {
            let _ = std::thread::Builder::new()
                .name("voice".into())
                .spawn(move || speak_all(rx));
        }
        Voice(Mutex::new(tx))
    }

    /// Reads `text` aloud at `rate` (-5 to 5), cutting off what is being read.
    pub(crate) fn say(&self, text: &str, rate: i32) {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send((text.to_string(), rate.clamp(-5, 5)));
        }
    }

    /// Stops what is being read.
    pub(crate) fn hush(&self) {
        self.say("", 0);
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
fn speak_all(rx: mpsc::Receiver<(String, i32)>) {
    use windows::Win32::Media::Speech::{SPF_ASYNC, SPF_PURGEBEFORESPEAK};
    use windows::core::PCWSTR;

    let Some(voice) = make_voice() else {
        return;
    };
    let mut now = RATE;
    for (text, rate) in rx {
        if !text.is_empty() && rate != now {
            now = rate;
            // SAFETY: the voice lives on this thread; SetRate takes a plain number.
            unsafe {
                let _ = voice.SetRate(rate);
            }
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let flags = (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32;
        // SAFETY: `wide` is a NUL-terminated UTF-16 string; SAPI copies it before an async Speak returns.
        unsafe {
            let _ = voice.Speak(PCWSTR(wide.as_ptr()), flags, None);
        }
    }
}

#[cfg(not(windows))]
fn speak_all(rx: mpsc::Receiver<(String, i32)>) {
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
