//! Microphone for push-to-talk: `Mic::start` records from the default input device on a `mic` thread (at
//! most `MAX_SECONDS`), `Mic::stop` ends it; the recording arrives in `Mic::take` as 16 kHz mono samples (what
//! Whisper needs), or an error such as no microphone. `prepare` turns the raw recording into that: low-pass
//! filtered before it is downsampled (no aliasing hiss), the DC offset removed, silence trimmed at both ends,
//! the level raised to a steady peak. The last recording is kept as `last-recording.wav` next to the models
//! (`%LOCALAPPDATA%\ggtestbim`), to check what the game heard. The stream opens at a press and closes `KEEP_OPEN` s after
//! the release (an open headset mic spoils the game sound); a non-Bluetooth microphone is preferred
//! (`pick_device`, `GGTESTBIM_MIC` picks one by name); a `PRE_ROLL` buffer and records a `TAIL` after the release, so the first and last words are not cut.

use std::sync::{Arc, Mutex, mpsc};

use bevy::prelude::*;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

pub struct MicPlugin;

impl Plugin for MicPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Mic::start_thread());
    }
}

/// Longest recording.
const MAX_SECONDS: usize = 15;
/// The rate Whisper listens at.
pub(crate) const RATE: u32 = 16_000;

type Recording = Result<Vec<f32>, String>;

/// Commands to the mic thread (true: record, false: stop) and its recordings.
#[derive(Resource)]
pub(crate) struct Mic {
    commands: Mutex<mpsc::Sender<bool>>,
    recordings: Mutex<mpsc::Receiver<Recording>>,
    pub(crate) recording: bool,
}

impl Mic {
    fn start_thread() -> Self {
        let (tx, rx) = mpsc::channel::<bool>();
        let (out_tx, out_rx) = mpsc::channel::<Recording>();
        let _ = std::thread::Builder::new()
            .name("mic".into())
            .spawn(move || listen(rx, out_tx));
        Mic {
            commands: Mutex::new(tx),
            recordings: Mutex::new(out_rx),
            recording: false,
        }
    }

    pub(crate) fn start(&mut self) {
        if !self.recording && self.commands.lock().is_ok_and(|tx| tx.send(true).is_ok()) {
            self.recording = true;
        }
    }

    pub(crate) fn stop(&mut self) {
        if self.recording {
            self.recording = false;
            if let Ok(tx) = self.commands.lock() {
                let _ = tx.send(false);
            }
        }
    }

    /// A finished recording, if one is ready.
    pub(crate) fn take(&self) -> Option<Recording> {
        self.recordings.lock().ok()?.try_recv().ok()
    }
}

/// Kept from before the key press (the first syllable is often spoken with it) and recorded after the
/// release (the last word often ends after it), in seconds.
const PRE_ROLL: f32 = 0.5;
const TAIL: f32 = 0.3;

/// What the input stream writes: the last `PRE_ROLL` s always, and the recording while `on`.
#[derive(Default)]
struct Tape {
    on: bool,
    pre: std::collections::VecDeque<f32>,
    rec: Vec<f32>,
}

/// The stream stays open this long after a release (a quick second press keeps its pre-roll), then closes.
const KEEP_OPEN: f32 = 2.0;

/// The mic thread: the stream opens at a press (or is still open from a press less than `KEEP_OPEN` s
/// ago); one recording per start/stop pair. It is closed when idle because an open headset mic keeps a
/// Bluetooth headset in its low-quality hands-free mode, which spoils the game sound.
fn listen(commands: mpsc::Receiver<bool>, out: mpsc::Sender<Recording>) {
    let tape = Arc::new(Mutex::new(Tape::default()));
    let mut stream: Option<(cpal::Stream, u32)> = None;
    loop {
        let start = if stream.is_some() {
            match commands.recv_timeout(std::time::Duration::from_secs_f32(KEEP_OPEN)) {
                Ok(c) => c,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    stream = None;
                    if let Ok(mut t) = tape.lock() {
                        t.pre.clear();
                    }
                    continue;
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        } else {
            match commands.recv() {
                Ok(c) => c,
                Err(_) => return,
            }
        };
        if !start {
            continue;
        }
        if stream.is_none() {
            match open(tape.clone()) {
                Ok(s) => stream = Some(s),
                Err(e) => {
                    while commands.recv().is_ok_and(|c| c) {}
                    let _ = out.send(Err(e));
                    continue;
                }
            }
        }
        if let Ok(mut t) = tape.lock() {
            let pre: Vec<f32> = t.pre.drain(..).collect();
            t.rec = pre;
            t.on = true;
        }
        // Record until the stop command (or the sender is gone), then a short tail.
        while commands.recv().is_ok_and(|c| c) {}
        std::thread::sleep(std::time::Duration::from_secs_f32(TAIL));
        let samples = tape
            .lock()
            .map(|mut t| {
                t.on = false;
                std::mem::take(&mut t.rec)
            })
            .unwrap_or_default();
        let rate = stream.as_ref().map_or(RATE, |s| s.1);
        let speech = prepare(&samples, rate);
        save_wav(&speech);
        let _ = out.send(Ok(speech));
    }
}

/// The microphone to record from: one whose name contains `GGTESTBIM_MIC`, else the first input that is not
/// a Bluetooth headset (recording from one drops it to hands-free quality for all sound), else the default.
fn pick_device(host: &cpal::Host) -> Option<cpal::Device> {
    let name = |d: &cpal::Device| {
        d.description()
            .map(|n| n.to_string().to_lowercase())
            .unwrap_or_default()
    };
    let inputs: Vec<cpal::Device> = host
        .input_devices()
        .map(|i| i.collect())
        .unwrap_or_default();
    if let Ok(want) = std::env::var("GGTESTBIM_MIC") {
        let want = want.to_lowercase();
        if let Some(d) = inputs.iter().find(|d| name(d).contains(&want)) {
            return Some(d.clone());
        }
    }
    let headset = |n: &str| {
        [
            "hands-free",
            "handsfree",
            "headset",
            "bluetooth",
            "airpods",
            "buds",
        ]
        .iter()
        .any(|w| n.contains(w))
    };
    inputs
        .iter()
        .find(|d| !headset(&name(d)))
        .cloned()
        .or_else(|| host.default_input_device())
}

/// Opens the default input device and records mono samples into `tape`; the stream and its rate.
fn open(tape: Arc<Mutex<Tape>>) -> Result<(cpal::Stream, u32), String> {
    let device = pick_device(&cpal::default_host()).ok_or("no microphone")?;
    let supported = device.default_input_config().map_err(|e| e.to_string())?;
    let config = supported.config();
    let rate = config.sample_rate;
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build::<f32>(&device, &config, tape),
        cpal::SampleFormat::I16 => build::<i16>(&device, &config, tape),
        cpal::SampleFormat::U16 => build::<u16>(&device, &config, tape),
        cpal::SampleFormat::I32 => build::<i32>(&device, &config, tape),
        f => return Err(format!("unsupported microphone format {f}")),
    }?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rate))
}

/// An input stream that averages the channels of each frame into `tape`: the pre-roll always, the recording
/// while on, up to `MAX_SECONDS`.
fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    tape: Arc<Mutex<Tape>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let limit = config.sample_rate as usize * MAX_SECONDS;
    let pre_len = (config.sample_rate as f32 * PRE_ROLL) as usize;
    device
        .build_input_stream(
            config,
            move |data: &[T], _: &cpal::InputCallbackInfo| {
                if let Ok(mut t) = tape.lock() {
                    for frame in data.chunks(channels) {
                        let sum: f32 = frame
                            .iter()
                            .map(|&s| <f32 as FromSample<T>>::from_sample_(s))
                            .sum();
                        let v = sum / frame.len() as f32;
                        if t.on {
                            if t.rec.len() < limit {
                                t.rec.push(v);
                            }
                        } else {
                            if t.pre.len() >= pre_len {
                                t.pre.pop_front();
                            }
                            t.pre.push_back(v);
                        }
                    }
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())
}

/// Taps of the anti-aliasing low-pass filter (odd, so it has a centre).
const TAPS: usize = 63;
/// Peak level of prepared speech, and the most it is amplified.
const PEAK: f32 = 0.9;
const MAX_GAIN: f32 = 20.0;
/// Silence trimming: 20 ms frames quieter than `QUIET` of the loudest frame are silence; `MARGIN` s is kept
/// around the speech.
const FRAME: usize = 320;
const QUIET: f32 = 0.05;
const MARGIN: f32 = 0.25;

/// A raw recording at `rate` Hz made ready for Whisper: 16 kHz, no DC offset, silence trimmed, normalized.
pub(crate) fn prepare(samples: &[f32], rate: u32) -> Vec<f32> {
    let mut s = resample(samples, rate, RATE);
    let mean = s.iter().sum::<f32>() / s.len().max(1) as f32;
    s.iter_mut().for_each(|v| *v -= mean);
    let s = trim(&s);
    let peak = s.iter().fold(0f32, |m, v| m.max(v.abs()));
    let gain = if peak > 0.0 {
        (PEAK / peak).min(MAX_GAIN)
    } else {
        1.0
    };
    s.iter().map(|v| v * gain).collect()
}

/// The speech part of 16 kHz samples: from the first to the last 20 ms frame louder than `QUIET` of the
/// loudest, with `MARGIN` around it.
fn trim(s: &[f32]) -> Vec<f32> {
    let rms: Vec<f32> = s
        .chunks(FRAME)
        .map(|f| (f.iter().map(|v| v * v).sum::<f32>() / f.len() as f32).sqrt())
        .collect();
    let loudest = rms.iter().copied().fold(0.0, f32::max);
    if loudest <= 0.0 {
        return s.to_vec();
    }
    let loud = |r: &f32| *r > loudest * QUIET;
    let first = rms.iter().position(loud).unwrap_or(0);
    let last = rms.iter().rposition(loud).unwrap_or(rms.len() - 1);
    let margin = (MARGIN * RATE as f32) as usize;
    let a = (first * FRAME).saturating_sub(margin);
    let b = ((last + 1) * FRAME + margin).min(s.len());
    s[a..b].to_vec()
}

/// Resampling from `from` Hz to `to` Hz: when going down, a windowed-sinc low-pass (Blackman, `TAPS` taps,
/// cut at 90 % of the new Nyquist frequency) first, then linear interpolation.
pub(crate) fn resample(samples: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || samples.is_empty() {
        return samples.to_vec();
    }
    let filtered = if to < from {
        low_pass(samples, 0.9 * to as f32 / 2.0 / from as f32)
    } else {
        samples.to_vec()
    };
    let n = (samples.len() as u64 * to as u64 / from as u64) as usize;
    let step = from as f64 / to as f64;
    (0..n)
        .map(|i| {
            let x = i as f64 * step;
            let j = x as usize;
            let t = (x - j as f64) as f32;
            let a = filtered[j.min(filtered.len() - 1)];
            let b = filtered[(j + 1).min(filtered.len() - 1)];
            a + (b - a) * t
        })
        .collect()
}

/// A windowed-sinc low-pass with its cutoff at `cut` of the sample rate (0..0.5).
fn low_pass(s: &[f32], cut: f32) -> Vec<f32> {
    let m = (TAPS - 1) as f32;
    let pi = std::f32::consts::PI;
    let mut taps: Vec<f32> = (0..TAPS)
        .map(|i| {
            let x = i as f32 - m / 2.0;
            let sinc = if x == 0.0 {
                2.0 * cut
            } else {
                (2.0 * pi * cut * x).sin() / (pi * x)
            };
            let w = 0.42 - 0.5 * (2.0 * pi * i as f32 / m).cos()
                + 0.08 * (4.0 * pi * i as f32 / m).cos();
            sinc * w
        })
        .collect();
    let sum: f32 = taps.iter().sum();
    taps.iter_mut().for_each(|t| *t /= sum);
    let half = TAPS / 2;
    (0..s.len())
        .map(|i| {
            taps.iter()
                .enumerate()
                .map(|(k, t)| {
                    let j = i as isize + k as isize - half as isize;
                    if j < 0 || j >= s.len() as isize {
                        0.0
                    } else {
                        s[j as usize] * t
                    }
                })
                .sum()
        })
        .collect()
}

/// Keeps the prepared speech as a 16 kHz mono 16-bit WAV in `%LOCALAPPDATA%\ggtestbim\last-recording.wav`.
fn save_wav(s: &[f32]) {
    let Some(dir) =
        std::env::var_os("LOCALAPPDATA").map(|d| std::path::PathBuf::from(d).join("ggtestbim"))
    else {
        return;
    };
    let _ = std::fs::create_dir_all(&dir);
    let data = (s.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&RATE.to_le_bytes());
    wav.extend_from_slice(&(RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data.to_le_bytes());
    for v in s {
        wav.extend_from_slice(&((v.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    let _ = std::fs::write(dir.join("last-recording.wav"), wav);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(hz: f32, rate: u32, secs: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize)
            .map(|i| (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin())
            .collect()
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    /// Downsampling 48 to 16 kHz keeps speech frequencies and removes what would fold back: a 1 kHz tone
    /// stays (rms ~0.71), a 12 kHz tone (above the new 8 kHz limit) is gone.
    #[test]
    fn resamples_without_aliasing() {
        let speech = resample(&sine(1000.0, 48_000, 0.5), 48_000, 16_000);
        assert_eq!(speech.len(), 8000);
        assert!(
            (rms(&speech[500..7500]) - 0.707).abs() < 0.03,
            "1 kHz rms {}",
            rms(&speech)
        );
        let alias = resample(&sine(12_000.0, 48_000, 0.5), 48_000, 16_000);
        assert!(
            rms(&alias[500..7500]) < 0.02,
            "12 kHz rms {}",
            rms(&alias[500..7500])
        );
        let same = sine(440.0, 16_000, 0.1);
        assert_eq!(resample(&same, 16_000, 16_000), same);
    }

    /// Quiet speech in silence: trimmed to the speech with margins, raised to the peak level.
    #[test]
    fn prepares_speech() {
        let mut s = vec![0.0f32; 16_000];
        s.extend(sine(300.0, 16_000, 0.5).iter().map(|v| v * 0.05));
        s.extend(vec![0.0f32; 16_000]);
        let p = prepare(&s, 16_000);
        let expected = 8000 + 2 * (MARGIN * RATE as f32) as usize;
        assert!(
            p.len().abs_diff(expected) <= FRAME * 2,
            "length {}",
            p.len()
        );
        let peak = p.iter().fold(0f32, |m, v| m.max(v.abs()));
        assert!((peak - PEAK).abs() < 0.01, "peak {peak}");
    }
}
