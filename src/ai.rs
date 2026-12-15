//! The watch's AI. Thinking is done by the local AI proxy (an OpenAI-compatible server, `api_url`, by default
//! `http://127.0.0.1:8787/v1`, reached from Windows through WSL's localhost forwarding): each request is a
//! streamed chat completion with a system and a user message; the answer grows as it streams and is cleaned of
//! the Markdown sections some backends append (`clean`). The model is one of `MODELS` (F4 on the watch; the
//! choice is kept in `selected.txt`). At start the proxy is checked (`GET /models`). Hearing stays local: Whisper base.en (English only, Apache 2.0) run by candle on the CPU
//! turns the player's recorded speech (made ready by `mic::prepare`) into text (`Ai::transcribe`, the result in
//! `Ai::heard`). Candle's worker pools are capped at `threads()` (`limit_threads`, set before anything starts).
//! Whisper is not part of the game: `Ai::download` (F9) fetches `SPEECH_FILES` (about 290 MB, resumed after an
//! interruption) into `%LOCALAPPDATA%\ggtestbim\models` and checks each file's SHA-256; a verified file gets a
//! `.ok` marker and is loaded on every start.
//! Other systems ask with `Ai::ask` and read `Ai::status` and `Ai::answer` each frame, or let it pick from a menu
//! with `Ai::choose` (the first option named in its answer, `pick_option`) and read `Ai::choice`; one request
//! runs at a time and nothing waits for it. A scripted run (`script`) plays with the AI off (`Status::Off`): no AI
//! thread, no proxy call, no download.

use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

use bevy::prelude::*;
use candle_core::IndexOp;
use candle_core::{Device, Tensor};
use candle_transformers::models::whisper;
use sha2::{Digest, Sha256};
use tokenizers::Tokenizer;

pub struct AiPlugin;

impl Plugin for AiPlugin {
    fn build(&self, app: &mut App) {
        // A scripted run plays without the AI.
        let ai = if crate::script::on() {
            Ai::off()
        } else {
            Ai::start()
        };
        app.insert_resource(ai).add_systems(Update, poll);
    }
}

/// The models the watch can think with (model ids of the proxy), on the watch by name.
pub(crate) const MODELS: [(&str, &str); 3] = [
    ("Gemini 3.1 Flash Lite", "junie/gemini-3.1-flash-lite"),
    ("Claude Haiku", "claude/haiku"),
    ("Gemini Flash", "junie/gemini-flash"),
];

/// The model used when none was chosen yet.
const DEFAULT_MODEL: usize = 0;

/// Longest wait for one answer.
const ANSWER_TIMEOUT: Duration = Duration::from_secs(90);

/// The proxy's base URL: `GGTESTBIM_AI_URL`, else the local proxy.
fn api_url() -> String {
    std::env::var("GGTESTBIM_AI_URL").unwrap_or_else(|_| "http://127.0.0.1:8787/v1".into())
}

/// A file of the model: name on disk, download URL (pinned to a commit), size in bytes, SHA-256.
pub(crate) struct ModelFile {
    pub(crate) name: &'static str,
    url: &'static str,
    pub(crate) size: u64,
    sha256: &'static str,
}

/// Whisper base.en (English only, Apache 2.0): weights, config, tokenizer.
pub(crate) const SPEECH_FILES: [ModelFile; 3] = [
    ModelFile {
        name: "whisper-base-en.safetensors",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/911407f4214e0e1d82085af863093ec0b66f9cd6/model.safetensors",
        size: 290_401_888,
        sha256: "d4dd5542fd6a1d35639e21384238f3bfe6c557c849d392b5905d33ee29e71db5",
    },
    ModelFile {
        name: "whisper-base-en-config.json",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/911407f4214e0e1d82085af863093ec0b66f9cd6/config.json",
        size: 1_937,
        sha256: "160c1df40a60d4ef5a6014d536fd845c33aabfd1f318458ac7f87cfe91ebbe76",
    },
    ModelFile {
        name: "whisper-base-en-tokenizer.json",
        url: "https://huggingface.co/openai/whisper-base.en/resolve/911407f4214e0e1d82085af863093ec0b66f9cd6/tokenizer.json",
        size: 2_405_679,
        sha256: "5eb60cec1e77aeeb6869a2bb5a8e01a84c3fe5d072d75369343021fe6f5310d0",
    },
];

/// The chosen model (its id in `selected.txt` in the models folder), else `DEFAULT_MODEL`.
fn selected_model(dir: &Path) -> usize {
    fs::read_to_string(dir.join("selected.txt"))
        .ok()
        .and_then(|id| MODELS.iter().position(|m| m.1 == id.trim()))
        .unwrap_or(DEFAULT_MODEL)
}

/// Bytes of speech recognition still to download (files not verified yet).
pub(crate) fn missing_bytes() -> u64 {
    let dir = models_dir();
    SPEECH_FILES
        .iter()
        .filter(|f| !verified(&dir, f))
        .map(|f| f.size)
        .sum()
}

/// Worker threads for the model at most (half the cores, 2 to 6).
fn threads() -> usize {
    std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(2, 6))
}

/// Caps candle's worker pools (it reads `RAYON_NUM_THREADS`) unless the player set it. Call first in `main`,
/// while the process has one thread.
pub(crate) fn limit_threads() {
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        // SAFETY: called at the start of `main`, before any other thread exists.
        unsafe { std::env::set_var("RAYON_NUM_THREADS", threads().to_string()) };
    }
}

#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Status {
    /// Checking that the AI proxy answers.
    Loading,
    Ready,
    /// Answering.
    Thinking,
    /// Downloading speech recognition.
    Downloading {
        done: u64,
        total: u64,
    },
    Error(String),
    /// Switched off for a scripted run: nothing is asked, downloaded or heard.
    Off,
}

enum Job {
    Check,
    Download,
    Ask {
        system: String,
        user: String,
    },
    Choose {
        system: String,
        user: String,
        options: Vec<String>,
    },
    /// 16 kHz mono speech to text.
    Transcribe(Vec<f32>),
    /// Think with this model from now on.
    Switch(usize),
}

enum Event {
    Status(Status),
    /// The answer so far.
    Text(String),
    /// The index of the chosen option.
    Choice(usize),
    /// Speech recognition is loaded.
    Hears,
    /// What the player said.
    Heard(String),
}

/// The AI's state and the latest answer; jobs go to the AI thread, its events come back each frame.
#[derive(Resource)]
pub(crate) struct Ai {
    pub(crate) status: Status,
    pub(crate) answer: String,
    /// The last menu choice, until taken.
    pub(crate) choice: Option<usize>,
    /// Speech recognition is loaded; the last thing heard, until taken.
    pub(crate) hears: bool,
    pub(crate) heard: Option<String>,
    /// The model in use (an index into `MODELS`).
    pub(crate) model: usize,
    jobs: mpsc::Sender<Job>,
    events: Mutex<mpsc::Receiver<Event>>,
}

impl Ai {
    /// Starts the AI thread: checks the proxy, loads speech recognition when it is downloaded.
    fn start() -> Self {
        let dir = models_dir();
        let model = selected_model(&dir);
        let (jobs, job_rx) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        std::thread::Builder::new()
            .name("ai".into())
            .spawn(move || worker(&dir, model, job_rx, event_tx))
            .expect("AI thread");
        let _ = jobs.send(Job::Check);
        Ai {
            status: Status::Loading,
            answer: String::new(),
            choice: None,
            hears: false,
            heard: None,
            model,
            jobs,
            events: Mutex::new(events),
        }
    }

    /// The AI switched off (a scripted run, `script`): no AI thread, so no proxy call, no download and no
    /// speech recognition; `ask`, `choose` and `transcribe` always say no.
    fn off() -> Self {
        let (jobs, _) = mpsc::channel();
        let (_, events) = mpsc::channel();
        Ai {
            status: Status::Off,
            answer: String::new(),
            choice: None,
            hears: false,
            heard: None,
            model: DEFAULT_MODEL,
            jobs,
            events: Mutex::new(events),
        }
    }

    /// Thinks with model `m` from now on (remembered for the next start; not while the AI is off).
    pub(crate) fn switch(&mut self, m: usize) {
        if m < MODELS.len() {
            self.model = m;
            if self.status == Status::Off {
                return;
            }
            let dir = models_dir();
            let _ = fs::create_dir_all(&dir);
            let _ = fs::write(dir.join("selected.txt"), MODELS[m].1);
            let _ = self.jobs.send(Job::Switch(m));
        }
    }

    /// Downloads (and then loads) speech recognition when it is missing and nothing runs.
    pub(crate) fn download(&mut self) {
        let total = missing_bytes();
        let idle = matches!(self.status, Status::Error(_) | Status::Ready);
        if total > 0 && idle {
            self.status = Status::Downloading { done: 0, total };
            let _ = self.jobs.send(Job::Download);
        }
    }

    /// Turns 16 kHz mono speech into text (in `heard`) when speech recognition is loaded and the AI is free.
    pub(crate) fn transcribe(&mut self, samples: Vec<f32>) -> bool {
        if !self.hears || self.status != Status::Ready {
            return false;
        }
        self.status = Status::Thinking;
        self.heard = None;
        let _ = self.jobs.send(Job::Transcribe(samples));
        true
    }

    /// Asks the model (a system and a user message) when the AI is free; false when it is not.
    pub(crate) fn ask(&mut self, system: &str, user: &str) -> bool {
        if self.status != Status::Ready {
            return false;
        }
        self.status = Status::Thinking;
        self.answer.clear();
        let _ = self.jobs.send(Job::Ask {
            system: system.into(),
            user: user.into(),
        });
        true
    }

    /// Lets the model pick one of `options` for the question; the index arrives in `choice`. False when the AI
    /// is not free.
    pub(crate) fn choose(&mut self, system: &str, user: &str, options: &[&str]) -> bool {
        if self.status != Status::Ready {
            return false;
        }
        self.status = Status::Thinking;
        self.choice = None;
        let _ = self.jobs.send(Job::Choose {
            system: system.into(),
            user: user.into(),
            options: options.iter().map(|o| o.to_string()).collect(),
        });
        true
    }
}

/// The AI thread's news: status changes, the growing answer, choices, speech.
fn poll(mut ai: ResMut<Ai>) {
    let events: Vec<Event> = match ai.events.lock() {
        Ok(rx) => rx.try_iter().collect(),
        Err(_) => return,
    };
    for e in events {
        match e {
            Event::Status(s) => ai.status = s,
            Event::Text(t) => ai.answer = t,
            Event::Choice(i) => ai.choice = Some(i),
            Event::Hears => ai.hears = true,
            Event::Heard(t) => ai.heard = Some(t),
        }
    }
}

/// `%LOCALAPPDATA%\ggtestbim\models`, else `models` next to the working directory.
fn models_dir() -> PathBuf {
    crate::game::data_dir("models")
}

/// The file is complete and was checked (its `.ok` marker exists).
fn verified(dir: &Path, f: &ModelFile) -> bool {
    fs::metadata(dir.join(f.name)).is_ok_and(|m| m.len() == f.size)
        && dir.join(format!("{}.ok", f.name)).exists()
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// The AI thread: checks the proxy, downloads and loads speech recognition, answers, one job at a time.
fn worker(dir: &Path, model: usize, jobs: mpsc::Receiver<Job>, events: mpsc::Sender<Event>) {
    let send = |e: Event| {
        let _ = events.send(e);
    };
    let mut ear: Option<Ear> = None;
    let mut active = model;
    let mut ready = Status::Error("AI proxy not checked".into());
    let load_ear = |ear: &mut Option<Ear>| {
        if ear.is_none() && SPEECH_FILES.iter().all(|f| verified(dir, f)) {
            match Ear::load(dir) {
                Ok(e) => {
                    *ear = Some(e);
                    send(Event::Hears);
                }
                Err(e) => send(Event::Status(Status::Error(format!("speech: {e}")))),
            }
        }
    };
    for job in jobs {
        match job {
            Job::Check => {
                load_ear(&mut ear);
                ready = match check_proxy() {
                    Ok(()) => Status::Ready,
                    Err(e) => Status::Error(e),
                };
                send(Event::Status(ready.clone()));
            }
            Job::Download => {
                match download_all(dir, &|done, total| {
                    send(Event::Status(Status::Downloading { done, total }));
                }) {
                    Ok(()) => load_ear(&mut ear),
                    Err(e) => send(Event::Status(Status::Error(format!("download: {e}")))),
                }
                send(Event::Status(ready.clone()));
            }
            Job::Switch(m) => active = m,
            Job::Transcribe(samples) => {
                if let Some(e) = ear.as_mut() {
                    send(Event::Heard(e.transcribe(&samples).unwrap_or_default()));
                }
                send(Event::Status(ready.clone()));
            }
            Job::Ask { system, user } => {
                let result = complete(MODELS[active].1, &system, &user, &mut |t| {
                    send(Event::Text(t));
                });
                if let Err(err) = result {
                    send(Event::Text(format!("(no answer: {err})")));
                }
                send(Event::Status(ready.clone()));
            }
            Job::Choose {
                system,
                user,
                options,
            } => {
                let prompt = format!("{user}\nReply with exactly one of: {}.", options.join(", "));
                let answer = complete(MODELS[active].1, &system, &prompt, &mut |_| {});
                if let Some(i) = answer.ok().and_then(|a| pick_option(&a, &options)) {
                    send(Event::Choice(i));
                }
                send(Event::Status(ready.clone()));
            }
        }
    }
}

/// The proxy answers (`GET /models`).
fn check_proxy() -> Result<(), String> {
    agent()
        .get(&format!("{}/models", api_url()))
        .call()
        .map(|_| ())
        .map_err(|e| format!("AI proxy not reachable at {} ({e})", api_url()))
}

/// The HTTP agent for the proxy (plain HTTP on localhost; long answers allowed).
fn agent() -> ureq::Agent {
    ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .timeout_global(Some(ANSWER_TIMEOUT))
            .build(),
    )
}

/// One streamed chat completion from the proxy with `model`; `on_text` gets the cleaned answer so far (also
/// used by `coach` on a thread of its own).
pub(crate) fn complete(
    model: &str,
    system: &str,
    user: &str,
    on_text: &mut dyn FnMut(String),
) -> Result<String, String> {
    let body = serde_json::json!({
        "model": model,
        "stream": true,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": user },
        ],
    });
    let resp = agent()
        .post(&format!("{}/chat/completions", api_url()))
        .header("Authorization", "Bearer local")
        .header("Content-Type", "application/json")
        .send(body.to_string())
        .map_err(|e| format!("AI proxy: {e}"))?;
    let mut answer = String::new();
    let reader = BufReader::new(resp.into_body().into_reader());
    for line in BufRead::lines(reader).map_while(Result::ok) {
        if let Some(t) = text_of_line(&line) {
            answer.push_str(&t);
            on_text(clean(&answer));
        }
    }
    let answer = clean(&answer);
    if answer.is_empty() {
        Err("the AI gave no answer".into())
    } else {
        Ok(answer)
    }
}

/// The text in one line of the proxy's reply: a streamed `data:` chunk's delta, or a whole non-streamed reply.
pub(crate) fn text_of_line(line: &str) -> Option<String> {
    let json = line.strip_prefix("data:").map_or(line, str::trim);
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let choice = v.get("choices")?.get(0)?;
    choice
        .get("delta")
        .or_else(|| choice.get("message"))?
        .get("content")?
        .as_str()
        .filter(|t| !t.is_empty())
        .map(String::from)
}

/// The answer without the Markdown sections some backends append (from the first heading on), bold marks and
/// surrounding space.
pub(crate) fn clean(text: &str) -> String {
    let body = text
        .lines()
        .take_while(|l| !l.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n");
    body.replace("**", "").trim().to_string()
}

/// The option an answer names first (a whole word, any case; for single letters only a standalone letter).
pub(crate) fn pick_option(answer: &str, options: &[String]) -> Option<usize> {
    let words: Vec<String> = answer
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    words
        .iter()
        .find_map(|w| options.iter().position(|o| o.to_lowercase() == *w))
}

/// Downloads every speech recognition file not yet verified; `progress(done, total)` in bytes over all.
fn download_all(dir: &Path, progress: &dyn Fn(u64, u64)) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(text)?;
    let missing: Vec<&ModelFile> = SPEECH_FILES.iter().filter(|f| !verified(dir, f)).collect();
    let total: u64 = missing.iter().map(|f| f.size).sum();
    let mut before = 0;
    for f in missing {
        download(dir, f, &|done| progress(before + done, total))?;
        before += f.size;
    }
    progress(total, total);
    Ok(())
}

/// One file: continues a `.part` left by an earlier try (an HTTP range request), checks the SHA-256, then
/// renames it and writes its `.ok` marker. A wrong checksum deletes the part so the next try starts over.
fn download(dir: &Path, f: &ModelFile, progress: &dyn Fn(u64)) -> Result<(), String> {
    let part = dir.join(format!("{}.part", f.name));
    let mut have = fs::metadata(&part).map_or(0, |m| m.len());
    if have > f.size {
        fs::remove_file(&part).map_err(text)?;
        have = 0;
    }
    if have < f.size {
        // HTTPS over the Windows TLS stack (ureq picks Rustls unless told otherwise).
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .provider(ureq::tls::TlsProvider::NativeTls)
                        .build(),
                )
                .build(),
        );
        let mut req = agent.get(f.url).header("User-Agent", "ggtestbim");
        if have > 0 {
            req = req.header("Range", &format!("bytes={have}-"));
        }
        let resp = req.call().map_err(text)?;
        // A server that ignores the range sends the whole file again.
        if have > 0 && resp.status() != 206 {
            have = 0;
        }
        let mut out = OpenOptions::new()
            .create(true)
            .write(true)
            .append(have > 0)
            .truncate(have == 0)
            .open(&part)
            .map_err(text)?;
        // Unlimited (the default body readers stop at 10 MB).
        let mut reader = resp.into_body().into_reader();
        let mut buf = vec![0u8; 1 << 16];
        let mut last = 0;
        loop {
            let n = reader.read(&mut buf).map_err(text)?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(text)?;
            have += n as u64;
            // About every 4 MB.
            if have - last > 1 << 22 {
                last = have;
                progress(have);
            }
        }
        out.flush().map_err(text)?;
    }
    if have != f.size || sha256_of(&part)? != f.sha256 {
        let _ = fs::remove_file(&part);
        return Err(format!("{} is damaged, try again", f.name));
    }
    let done = dir.join(f.name);
    fs::rename(&part, &done).map_err(text)?;
    fs::write(dir.join(format!("{}.ok", f.name)), f.sha256).map_err(text)?;
    Ok(())
}

/// Lowercase hex SHA-256 of a file.
fn sha256_of(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(text)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = file.read(&mut buf).map_err(text)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Speech recognition: Whisper base, its tokenizer, the mel filter bank and the special tokens.
struct Ear {
    model: whisper::model::Whisper,
    tokenizer: Tokenizer,
    config: whisper::Config,
    filters: Vec<f32>,
    sot: u32,
    no_timestamps: u32,
    eot: u32,
    /// `<|startofprev|>` and `VOCABULARY` as tokens: put before `sot` as "earlier text", it makes Whisper
    /// prefer the game's words (dogs, spiders, purple, pets...) over sound-alikes.
    prompt: Vec<u32>,
}

/// Words the commands and questions use, given to Whisper as the text before the recording.
const VOCABULARY: &str = " Make the dogs friendly. Turn the wolves into giant purple spiders. Give me two pets \
and three artifacts. Make it night, more fog, less gravity, double jump, heal me. Players, cats, rats, bears, \
lizards, robots, birds, trees, towers, pits, bridges, hills, rope, flashlight, pistol, ammo. How do dogs find me?";

/// Longest transcript in tokens.
const MAX_HEARD: usize = 96;

impl Ear {
    fn load(dir: &Path) -> Result<Self, String> {
        let config: whisper::Config =
            serde_json::from_slice(&fs::read(dir.join(SPEECH_FILES[1].name)).map_err(text)?)
                .map_err(text)?;
        // SAFETY: the weights file is ours (checked by SHA-256) and is not changed while mapped.
        let vb = unsafe {
            candle_nn::VarBuilder::from_mmaped_safetensors(
                &[dir.join(SPEECH_FILES[0].name)],
                whisper::DTYPE,
                &Device::Cpu,
            )
        }
        .map_err(text)?;
        let model = whisper::model::Whisper::load(&vb, config.clone()).map_err(text)?;
        let tokenizer = Tokenizer::from_file(dir.join(SPEECH_FILES[2].name)).map_err(text)?;
        let id = |t: &str| {
            tokenizer
                .token_to_id(t)
                .ok_or_else(|| format!("no token {t}"))
        };
        let mut prompt = vec![id("<|startofprev|>")?];
        prompt.extend(tokenizer.encode(VOCABULARY, false).map_err(text)?.get_ids());
        Ok(Ear {
            prompt,
            sot: id(whisper::SOT_TOKEN)?,
            no_timestamps: id(whisper::NO_TIMESTAMPS_TOKEN)?,
            eot: id(whisper::EOT_TOKEN)?,
            filters: mel_filters(config.num_mel_bins),
            model,
            tokenizer,
            config,
        })
    }

    /// 16 kHz mono speech (at most 30 s) to text in Whisper's 30 s window, decoded greedily without timestamps.
    fn transcribe(&mut self, samples: &[f32]) -> Result<String, String> {
        // candle pads the samples with 30 s of silence itself; the first 30 s window is what Whisper reads.
        let pcm = &samples[..samples.len().min(whisper::N_SAMPLES)];
        let mel = whisper::audio::pcm_to_mel(&self.config, pcm, &self.filters);
        let bins = self.config.num_mel_bins;
        let frames = mel.len() / bins;
        let mel = Tensor::from_vec(mel, (1, bins, frames), &Device::Cpu)
            .and_then(|m| m.narrow(2, 0, frames.min(whisper::N_FRAMES)))
            .map_err(text)?;
        let audio = self.model.encoder.forward(&mel, true).map_err(text)?;
        // The last position's logits for a token sequence.
        let mut logits = |tokens: &[u32], flush: bool| -> Result<Vec<f32>, String> {
            let t = Tensor::new(tokens, &Device::Cpu)
                .and_then(|t| t.unsqueeze(0))
                .map_err(text)?;
            let ys = self
                .model
                .decoder
                .forward(&t, &audio, flush)
                .map_err(text)?;
            let last = ys.dim(1).map_err(text)? - 1;
            self.model
                .decoder
                .final_linear(&ys.i((..1, last..)).map_err(text)?)
                .and_then(|l| l.i((0, 0)))
                .and_then(|l| l.to_vec1::<f32>())
                .map_err(text)
        };
        // The vocabulary prompt, then what an English-only model starts with (no language or task tokens).
        let mut tokens = self.prompt.clone();
        tokens.extend([self.sot, self.no_timestamps]);
        let start = tokens.len();
        for i in 0..MAX_HEARD {
            let mut l = logits(&tokens, i == 0)?;
            for &s in &self.config.suppress_tokens {
                if let Some(v) = l.get_mut(s as usize) {
                    *v = f32::NEG_INFINITY;
                }
            }
            let next = l
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map(|(i, _)| i as u32)
                .ok_or("no logits")?;
            if next == self.eot {
                break;
            }
            tokens.push(next);
        }
        self.tokenizer
            .decode(&tokens[start..], true)
            .map(|t| t.trim().to_string())
            .map_err(text)
    }
}

/// Whisper's mel filter bank (as librosa's `filters.mel` with Slaney scale and norm, 16 kHz, 400-point FFT):
/// `bins` triangular filters over the 201 FFT frequencies, row after row.
pub(crate) fn mel_filters(bins: usize) -> Vec<f32> {
    let sr = whisper::SAMPLE_RATE as f64;
    let n_freqs = whisper::N_FFT / 2 + 1;
    // Slaney mel scale: linear below 1 kHz, logarithmic above.
    let (f_sp, min_log_hz) = (200.0 / 3.0, 1000.0);
    let min_log_mel = min_log_hz / f_sp;
    let logstep = 6.4f64.ln() / 27.0;
    let hz_to_mel = |f: f64| {
        if f < min_log_hz {
            f / f_sp
        } else {
            min_log_mel + (f / min_log_hz).ln() / logstep
        }
    };
    let mel_to_hz = |m: f64| {
        if m < min_log_mel {
            m * f_sp
        } else {
            min_log_hz * ((m - min_log_mel) * logstep).exp()
        }
    };
    let top = hz_to_mel(sr / 2.0);
    let points: Vec<f64> = (0..bins + 2)
        .map(|i| mel_to_hz(top * i as f64 / (bins + 1) as f64))
        .collect();
    let freqs: Vec<f64> = (0..n_freqs)
        .map(|i| i as f64 * sr / whisper::N_FFT as f64)
        .collect();
    let mut out = vec![0f32; bins * n_freqs];
    for m in 0..bins {
        let (lo, mid, hi) = (points[m], points[m + 1], points[m + 2]);
        let norm = 2.0 / (hi - lo);
        for (k, &f) in freqs.iter().enumerate() {
            let w = ((f - lo) / (mid - lo)).min((hi - f) / (hi - mid)).max(0.0);
            out[m * n_freqs + k] = (w * norm) as f32;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    /// End to end with the proxy and a model (`GGTESTBIM_MODEL`, else the default): an answer and a menu
    /// choice, with timings. Run by hand: `<test exe> ai::tests::answers --ignored --nocapture`.
    #[test]
    #[ignore]
    fn answers() {
        check_proxy().unwrap();
        let model = std::env::var("GGTESTBIM_MODEL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_MODEL);
        let t = Instant::now();
        let answer = complete(
            MODELS[model].1,
            "You are the smartwatch of a player in a survival game. One short sentence, plain text.",
            "Dogs hunt me at night, what now?",
            &mut |_| {},
        )
        .unwrap();
        println!(
            "{} answered in {:?}: {answer}",
            MODELS[model].0,
            t.elapsed()
        );
        let options = ["Hunters", "Stalkers", "Lull", "Balanced"].map(String::from);
        let t = Instant::now();
        let reply = complete(
            MODELS[model].1,
            "Answer with exactly one word from the options.",
            "The player hides indoors and crouches all the time. Options: Hunters (for a player who fights \
             openly), Stalkers (for a player who hides), Lull, Balanced. Reply with exactly one of: Hunters, \
             Stalkers, Lull, Balanced.",
            &mut |_| {},
        )
        .unwrap();
        println!(
            "choice {:?} from {reply:?} in {:?}",
            pick_option(&reply, &options),
            t.elapsed()
        );
        assert_eq!(pick_option(&reply, &options), Some(1));
    }

    /// The proxy's streamed and whole replies are read, appended sections cut, and the first option an answer
    /// names found.
    #[test]
    fn reads_proxy_replies() {
        let chunk = r#"data: {"choices":[{"index":0,"delta":{"content":"Run now."}}]}"#;
        assert_eq!(text_of_line(chunk).as_deref(), Some("Run now."));
        let whole = r#"{"choices":[{"index":0,"message":{"role":"assistant","content":"Hide."}}]}"#;
        assert_eq!(text_of_line(whole).as_deref(), Some("Hide."));
        assert_eq!(text_of_line("data: [DONE]"), None);
        assert_eq!(
            text_of_line(r#"data: {"choices":[{"delta":{"content":""}}]}"#),
            None
        );
        assert_eq!(
            clean("Climb a **roof**.\n\n### Changes\n- No project code changes were made."),
            "Climb a roof."
        );
        let options = ["Hunters", "Stalkers", "Lull", "Balanced"].map(String::from);
        assert_eq!(pick_option("Stalkers.", &options), Some(1));
        assert_eq!(pick_option("I pick **lull** here", &options), Some(2));
        assert_eq!(pick_option("none", &options), None);
        let letters = ["A", "B", "Z"].map(String::from);
        assert_eq!(pick_option("Answer: Z", &letters), Some(2));
    }

    /// The chosen model is read back from `selected.txt`; nothing or an unknown id means the default.
    #[test]
    fn selected_model_is_remembered() {
        let dir = std::env::temp_dir().join(format!("ggtestbim-model-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(selected_model(&dir), DEFAULT_MODEL);
        fs::write(dir.join("selected.txt"), MODELS[2].1).unwrap();
        assert_eq!(selected_model(&dir), 2);
        fs::write(dir.join("selected.txt"), "nonsense").unwrap();
        assert_eq!(selected_model(&dir), DEFAULT_MODEL);
        let _ = fs::remove_dir_all(&dir);
    }

    /// End to end speech: downloads the missing models (Whisper 290 MB), loads Whisper and transcribes a WAV
    /// (16 kHz mono 16-bit; made by Windows' speech synthesizer) from `GGTESTBIM_WAV`, with timings. Run by
    /// hand: `<test exe> ai::tests::hears --ignored --nocapture`.
    #[test]
    #[ignore]
    fn hears() {
        limit_threads();
        let dir = models_dir();
        download_all(&dir, &|_, _| {}).unwrap();
        let t = std::time::Instant::now();
        let mut ear = Ear::load(&dir).unwrap();
        println!("whisper loaded in {:?}", t.elapsed());
        // A 16-bit PCM WAV at any rate and channel count, made ready as the game does.
        let wav = fs::read(std::env::var("GGTESTBIM_WAV").unwrap()).unwrap();
        let channels = usize::from(u16::from_le_bytes([wav[22], wav[23]]));
        let rate = u32::from_le_bytes([wav[24], wav[25], wav[26], wav[27]]);
        let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
        let pcm: Vec<f32> = wav[data..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes(*b) as f32 / 32768.0)
            .collect();
        let mono: Vec<f32> = pcm
            .chunks(channels)
            .map(|c| c.iter().sum::<f32>() / channels as f32)
            .collect();
        let samples = crate::mic::prepare(&mono, rate);
        let t = std::time::Instant::now();
        let heard = ear.transcribe(&samples).unwrap();
        println!("heard in {:?}: {heard}", t.elapsed());
        assert!(heard.to_lowercase().contains("dog"), "heard: {heard}");
    }

    /// The AI agent changes settings for a compound wish through the real proxy (the model from
    /// `GGTESTBIM_MODEL`, an index into `MODELS`). Run by hand: `<test exe> agent_changes --ignored --nocapture`.
    #[test]
    #[ignore]
    fn agent_changes_settings() {
        use crate::commands::{AGENT_SYSTEM, Command, agent_prompt, agent_reply};
        use crate::creatures::Species;
        use crate::game::{Design, Games};
        use crate::tuning::Knob;
        check_proxy().unwrap();
        let model = std::env::var("GGTESTBIM_MODEL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_MODEL);
        let wish =
            "turn the dogs into giant purple spiders, and give me two pet bears... no, two pets";
        let t = Instant::now();
        let answer = complete(
            MODELS[model].1,
            AGENT_SYSTEM,
            &agent_prompt(
                &Design::default().parts(),
                &Games::at(std::env::temp_dir().join("ggtestbim-no-games")),
                wish,
            ),
            &mut |_| {},
        )
        .unwrap();
        println!(
            "{} answered in {:?}: {answer}",
            MODELS[model].0,
            t.elapsed()
        );
        let (cmds, say) = agent_reply(&answer);
        println!("{cmds:?} / {say:?}");
        assert!(cmds.contains(&Command::Species(Species::Spider)));
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::CreatureColor(Some(("purple", _)))))
        );
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::Tune(Knob::Size, _)))
        );
        assert!(
            cmds.iter()
                .any(|c| matches!(c, Command::Tune(Knob::Pets, _)))
        );
    }

    /// The mel filters are Slaney-normalized triangles that cover the spectrum in order (80 x 201).
    #[test]
    fn mel_filter_bank() {
        let f = mel_filters(80);
        assert_eq!(f.len(), 80 * 201);
        let peak = |m: usize| {
            (0..201)
                .max_by(|a, b| f[m * 201 + a].total_cmp(&f[m * 201 + b]))
                .unwrap()
        };
        assert!(f.iter().all(|v| *v >= 0.0));
        assert!((0..79).all(|m| peak(m) <= peak(m + 1)));
        // The Slaney-normalized first filter at the 40 Hz bin: 2 / (f2 - f0) * 40 / f1.
        assert!((f[1] - 0.02486).abs() < 0.0002, "first filter {}", f[1]);
    }

    /// The checksum is the SHA-256 of the file; a file counts as there only with the right size and marker.
    #[test]
    fn checksum_and_marker() {
        let dir = std::env::temp_dir().join(format!("ggtestbim-ai-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("abc.txt");
        fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_of(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let f = ModelFile {
            name: "abc.txt",
            url: "",
            size: 3,
            sha256: "",
        };
        assert!(!verified(&dir, &f));
        fs::write(dir.join("abc.txt.ok"), b"").unwrap();
        assert!(verified(&dir, &f));
        let _ = fs::remove_dir_all(&dir);
    }
}
