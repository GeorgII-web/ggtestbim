//! Callouts: what the other players shout. `rivals` queues a shout (`Callouts::shout`) when something
//! happens to one: an enemy that spots the player ("Contact!"), calls on the player to surrender, reloads,
//! runs out of ammo, is hit, calls a medic, is aimed at, sees a mate fall or its band fall back; a medic that
//! heals; a neutral one aimed at ("Don't shoot!"); a friend the player hits ("Check your fire!") or that
//! turns on the player for it ("Traitor!"); a friend that sees a foe the player does not
//! (`sighting`: "Enemy sniper to the north, 125 meters!", the way and distance from the player) or answers
//! the player's call. `speak_callouts` picks at most one shout at a time (by `Call::rank`, after
//! `GAP` s of quiet, a speaker not within `PER_SPEAKER` s, a call not within its `Call::gap`; an urgent call,
//! `Call::urgent`, needs neither the quiet nor the speaker's pause), drops the rest,
//! and shows it as a subtitle at the bottom of the screen ("Enemy tank: Surrender!", in the side's colour)
//! and speaks it on a voice of its own (`CalloutVoice`: Windows SAPI on a `callouts` thread, so the watch is
//! never cut off) in the speaker's voice (`voice_of`: a male or female voice and a pitch of its own): an
//! enemy's or a neutral one's yell is heard within `YELL` m, softer with distance (`loudness`); a friend's
//! comes over the radio, at full volume within `RADIO` m. The watch's voice switch (`Knob::Voice`) silences
//! them too (the subtitles stay); the game volume (`Knob::Volume`) scales them. A scripted run shows and
//! counts them (`said`, `by_call`; script counters `callouts`, `callout:<call>`) without a sound.

use std::collections::HashMap;
use std::sync::{Mutex, mpsc};

use bevy::prelude::*;

use crate::tactics::Role;
use crate::targets::Side;
use crate::tuning::{Knob, Tuning};

pub struct CalloutsPlugin;

impl Plugin for CalloutsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Callouts::default())
            .insert_resource(CalloutVoice::start())
            .add_systems(Startup, setup_subtitle)
            .add_systems(Update, speak_callouts);
    }
}

/// Seconds of quiet between two callouts, before one speaker talks again, and a subtitle stays.
const GAP: f32 = 1.4;
const PER_SPEAKER: f32 = 7.0;
const SUBTITLE: f32 = 3.0;
/// An enemy's or a neutral one's yell carries this far (m); a friend's radio this far.
pub(crate) const YELL: f32 = 60.0;
pub(crate) const RADIO: f32 = 200.0;

/// What a shout is about.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum Call {
    /// An enemy sees the player.
    Spotted,
    /// A friend sees a foe the player does not see (its text by `sighting`).
    Sighting,
    /// An enemy calls on the player to give up (the player is weak, or they are many).
    Surrender,
    Reloading,
    /// Its own weapon ran dry: the sidearm now.
    Dry,
    Hit,
    /// Badly hurt with a medic of its side near.
    Medic,
    /// A medic heals someone (the player too).
    Healing,
    /// A band mate fell.
    ManDown,
    /// Its band falls back to regroup.
    Regroup,
    /// The player aims at it.
    Aimed,
    /// A neutral one the player aims at.
    DontShoot,
    /// A friend answers the player's call.
    Coming,
    /// A friend the player hit (friendly fire), and one that has had enough of it.
    CheckFire,
    Traitor,
}

impl Call {
    pub(crate) const ALL: [Call; 15] = [
        Call::Spotted,
        Call::Sighting,
        Call::Surrender,
        Call::Reloading,
        Call::Dry,
        Call::Hit,
        Call::Medic,
        Call::Healing,
        Call::ManDown,
        Call::Regroup,
        Call::Aimed,
        Call::DontShoot,
        Call::Coming,
        Call::CheckFire,
        Call::Traitor,
    ];

    /// The call's name for the script counters (`callout:surrender`).
    pub(crate) fn name(self) -> &'static str {
        match self {
            Call::Spotted => "spotted",
            Call::Sighting => "sighting",
            Call::Surrender => "surrender",
            Call::Reloading => "reloading",
            Call::Dry => "dry",
            Call::Hit => "hit",
            Call::Medic => "medic",
            Call::Healing => "healing",
            Call::ManDown => "man-down",
            Call::Regroup => "regroup",
            Call::Aimed => "aimed",
            Call::DontShoot => "dont-shoot",
            Call::Coming => "coming",
            Call::CheckFire => "check-fire",
            Call::Traitor => "traitor",
        }
    }

    /// What it may shout (one picked at random); a sighting's text is made by `sighting`.
    pub(crate) fn lines(self) -> &'static [&'static str] {
        match self {
            Call::Spotted => &[
                "Contact!",
                "There, over there!",
                "Target spotted!",
                "Found you!",
            ],
            Call::Sighting => &["Enemy near!"],
            Call::Surrender => &[
                "Surrender!",
                "Give up, you're surrounded!",
                "Drop your weapon!",
                "Hands up!",
                "It's over, surrender!",
            ],
            Call::Reloading => &["Reloading!", "Cover me, I'm reloading!", "Changing mag!"],
            Call::Dry => &["I'm out of ammo!", "Out of ammo, switching to pistol!"],
            Call::Hit => &["I'm hit!", "Taking fire!", "Argh!"],
            Call::Medic => &["Medic!", "I need a medic!", "Medic, over here!"],
            Call::Healing => &[
                "Hold still, I've got you.",
                "Patching you up.",
                "Stay with me!",
            ],
            Call::ManDown => &["Man down!", "We lost one!", "They got one of us!"],
            Call::Regroup => &[
                "Fall back! Regroup!",
                "Pull back, regroup on me!",
                "Back, back!",
            ],
            Call::Aimed => &[
                "Watch out, I'm targeted!",
                "They're aiming at me!",
                "Moving!",
            ],
            Call::DontShoot => &["Don't shoot!", "Easy, easy!", "I'm not your enemy!"],
            Call::Coming => &["On my way!", "Coming to you!", "I've got your back!"],
            Call::CheckFire => &[
                "Check your fire!",
                "Hey, I'm on your side!",
                "Friendly! Friendly!",
                "Watch where you shoot!",
            ],
            Call::Traitor => &[
                "Traitor!",
                "That's it, you're dead!",
                "You'll pay for that!",
            ],
        }
    }

    /// Which goes first when several want to be said at once (higher first).
    pub(crate) fn rank(self) -> u8 {
        match self {
            Call::Sighting | Call::ManDown | Call::Traitor => 9,
            Call::Regroup | Call::Surrender => 8,
            Call::Medic | Call::Coming => 7,
            Call::Spotted | Call::DontShoot | Call::CheckFire => 6,
            Call::Dry | Call::Healing => 5,
            Call::Aimed => 4,
            Call::Reloading => 3,
            Call::Hit => 2,
        }
    }

    /// Said at once, even right after another shout or the same speaker's: a friend turning on the player.
    pub(crate) fn urgent(self) -> bool {
        self == Call::Traitor
    }

    /// Seconds before the same call is heard again from a side.
    pub(crate) fn gap(self) -> f32 {
        match self {
            Call::Surrender => 9.0,
            Call::Sighting => 5.0,
            Call::Coming | Call::Healing => 10.0,
            Call::Spotted | Call::Regroup => 6.0,
            Call::ManDown | Call::Medic | Call::Dry => 5.0,
            Call::Reloading | Call::Aimed | Call::DontShoot => 4.0,
            Call::Hit | Call::CheckFire | Call::Traitor => 3.0,
        }
    }
}

/// One shout wanted: who, where, its side and role, the call, and its text when not one of the call's lines.
#[derive(Clone, Debug)]
pub(crate) struct Shout {
    pub(crate) by: Entity,
    pub(crate) at: Vec3,
    pub(crate) side: Side,
    pub(crate) role: Role,
    pub(crate) call: Call,
    pub(crate) text: Option<String>,
}

/// The shouts wanted this frame, when each speaker and call was last heard, and what was said.
#[derive(Resource, Default)]
pub(crate) struct Callouts {
    queue: Vec<Shout>,
    by: HashMap<Entity, f32>,
    calls: HashMap<(Call, bool), f32>,
    quiet_until: f32,
    picks: u32,
    /// How many were said since the start, by call, and the last one as shown.
    pub(crate) said: u32,
    pub(crate) by_call: HashMap<Call, u32>,
    pub(crate) last: String,
}

impl Callouts {
    /// Wants `call` said by `by` (one of the call's lines).
    pub(crate) fn shout(&mut self, by: Entity, at: Vec3, side: Side, role: Role, call: Call) {
        self.queue.push(Shout {
            by,
            at,
            side,
            role,
            call,
            text: None,
        });
    }

    /// Wants `call` said by `by` in these words.
    pub(crate) fn shout_text(
        &mut self,
        by: Entity,
        at: Vec3,
        side: Side,
        role: Role,
        call: Call,
        text: String,
    ) {
        self.queue.push(Shout {
            by,
            at,
            side,
            role,
            call,
            text: Some(text),
        });
    }
}

/// A friend's report of a foe the player does not see: what it is (`what`: "enemy sniper", "creature"), the
/// way from the player (`dir`, flat) and the distance rounded to 5 m (`pick` chooses the wording):
/// "Enemy sniper to the north, 125 meters!", "I see an enemy to the east, 40 meters!".
pub(crate) fn sighting(what: &str, dir: Vec3, distance: f32, pick: u32) -> String {
    let way = crate::coach::compass(dir);
    let d = ((distance / 5.0).round() * 5.0).max(5.0) as u32;
    let a = if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    let mut cap = what.to_string();
    if let Some(f) = cap.get_mut(0..1) {
        f.make_ascii_uppercase();
    }
    match pick % 3 {
        0 => format!("{cap} to the {way}, {d} meters!"),
        1 => format!("I see {a} {what} to the {way}, {d} meters!"),
        _ => format!("Contact! {cap}, {way}, {d} meters!"),
    }
}

/// How loud a shout is (0 to 100) at `distance` m from the player: a friend's radio is full within `RADIO`;
/// a yell is full within 8 m and softer to 20 at `YELL`; None when it is not heard.
pub(crate) fn loudness(side: Side, distance: f32) -> Option<u32> {
    if side == Side::Friend {
        return (distance <= RADIO).then_some(100);
    }
    if distance > YELL {
        return None;
    }
    let k = ((distance - 8.0) / (YELL - 8.0)).clamp(0.0, 1.0);
    Some((100.0 - 80.0 * k).round() as u32)
}

/// A speaker's own voice from its entity: male or female, a pitch from -6 to 6 (SAPI `absmiddle`).
pub(crate) fn voice_of(e: Entity) -> (bool, i32) {
    let mut h = e.to_bits().wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 29;
    (h & 1 == 0, ((h >> 8) % 13) as i32 - 6)
}

/// The SAPI XML for a shout: the voice (a preference, not required), pitch, rate, volume, the text escaped.
pub(crate) fn xml(text: &str, male: bool, pitch: i32, rate: i32, volume: u32) -> String {
    let safe = text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let gender = if male { "Male" } else { "Female" };
    format!(
        "<voice optional=\"Gender={gender}\"><pitch absmiddle=\"{pitch}\"><rate absspeed=\"{rate}\"><volume level=\"{volume}\">{safe}</volume></rate></pitch></voice>"
    )
}

/// Who says it on the subtitle: "Enemy tank", "Friend medic", "Neutral soldier".
fn speaker(side: Side, role: Role) -> String {
    let s = match side {
        Side::Enemy => "Enemy",
        Side::Friend => "Friend",
        Side::Neutral => "Neutral",
    };
    format!("{s} {}", role.name())
}

/// The subtitle at the bottom of the screen and the seconds it still shows.
#[derive(Component)]
struct Subtitle(f32);

fn setup_subtitle(mut commands: Commands) {
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(110.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|c| {
            c.spawn((
                Text::new(""),
                TextFont {
                    font_size: FontSize::Px(20.0),
                    ..default()
                },
                TextColor(Color::WHITE),
                TextShadow::default(),
                Subtitle(0.0),
            ));
        });
}

/// Picks the shout to say now (if any), shows it, speaks it and notes it; the others of the frame are dropped.
fn speak_callouts(
    time: Res<Time>,
    tuning: Res<Tuning>,
    voice: Res<CalloutVoice>,
    mut calls: ResMut<Callouts>,
    player: Single<&Transform, With<crate::player::Player>>,
    mut subtitle: Single<(&mut Text, &mut TextColor, &mut Subtitle)>,
) {
    let now = time.elapsed_secs();
    let ear = player.translation;
    let (text, color, sub) = &mut *subtitle;
    sub.0 -= time.delta_secs();
    if sub.0 <= 0.0 && !text.0.is_empty() {
        text.0.clear();
    }
    let mut queue = std::mem::take(&mut calls.queue);
    let quiet = now < calls.quiet_until;
    if queue.is_empty() || (quiet && !queue.iter().any(|s| s.call.urgent())) {
        return;
    }
    queue.sort_by_key(|s| std::cmp::Reverse(s.call.rank()));
    let pick = queue.into_iter().find_map(|s| {
        if quiet && !s.call.urgent() {
            return None;
        }
        let friendly = s.side == Side::Friend;
        let free = (s.call.urgent() || calls.by.get(&s.by).is_none_or(|t| now - t >= PER_SPEAKER))
            && calls
                .calls
                .get(&(s.call, friendly))
                .is_none_or(|t| now - t >= s.call.gap());
        let loud = loudness(s.side, s.at.distance(ear))?;
        free.then_some((s, loud))
    });
    let Some((s, loud)) = pick else {
        return;
    };
    calls.picks = calls.picks.wrapping_add(1);
    let words = s.text.clone().unwrap_or_else(|| {
        let lines = s.call.lines();
        lines[calls.picks as usize % lines.len()].to_string()
    });
    calls.quiet_until = now + GAP;
    calls.by.insert(s.by, now);
    calls.calls.insert((s.call, s.side == Side::Friend), now);
    calls.by.retain(|_, t| now - *t < PER_SPEAKER * 2.0);
    calls.said += 1;
    *calls.by_call.entry(s.call).or_default() += 1;
    let shown = format!("{}: {words}", speaker(s.side, s.role));
    text.0 = shown.clone();
    color.0 = match s.side {
        Side::Enemy => Color::srgb(1.0, 0.55, 0.5),
        Side::Friend => Color::srgb(0.55, 1.0, 0.6),
        Side::Neutral => Color::srgb(1.0, 0.92, 0.5),
    };
    sub.0 = SUBTITLE;
    calls.last = shown;
    if tuning.on(Knob::Voice) {
        let (male, pitch) = voice_of(s.by);
        let rate = if s.side == Side::Friend { 1 } else { 3 };
        let volume = (loud as f32 * tuning.get(Knob::Volume).clamp(0.0, 1.0)).round() as u32;
        voice.say(&xml(&words, male, pitch, rate, volume));
    }
}

/// Sends a shout's SAPI XML to the callouts' own voice thread.
#[derive(Resource)]
pub(crate) struct CalloutVoice(Mutex<mpsc::Sender<String>>);

impl CalloutVoice {
    fn start() -> Self {
        let (tx, rx) = mpsc::channel::<String>();
        // A scripted run stays silent: no voice thread, the shouts go nowhere.
        if !crate::script::on() {
            let _ = std::thread::Builder::new()
                .name("callouts".into())
                .spawn(move || speak_all(rx));
        }
        CalloutVoice(Mutex::new(tx))
    }

    fn say(&self, xml: &str) {
        if let Ok(tx) = self.0.lock() {
            let _ = tx.send(xml.to_string());
        }
    }
}

/// Speaks each shout as it comes (XML, asynchronous; a shout waits for the one before it).
#[cfg(windows)]
fn speak_all(rx: mpsc::Receiver<String>) {
    use windows::Win32::Media::Speech::{ISpVoice, SPF_ASYNC, SPF_IS_XML, SpVoice};
    use windows::Win32::System::Com::{
        CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
    };
    use windows::core::PCWSTR;
    // SAFETY: COM is set up on this thread before the voice is made; the voice stays on this thread.
    let voice: ISpVoice = match unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&SpVoice, None, CLSCTX_ALL)
    } {
        Ok(v) => v,
        Err(_) => return,
    };
    for xml in rx {
        let wide: Vec<u16> = xml.encode_utf16().chain(std::iter::once(0)).collect();
        let flags = (SPF_ASYNC.0 | SPF_IS_XML.0) as u32;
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
    use super::*;

    /// A friend's report names what, the way from the player and the distance in 5 m steps.
    #[test]
    fn sightings_in_words() {
        let n = Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(
            sighting("enemy sniper", n, 123.0, 0),
            "Enemy sniper to the north, 125 meters!"
        );
        assert_eq!(
            sighting("enemy", Vec3::X, 41.0, 1),
            "I see an enemy to the east, 40 meters!"
        );
        assert_eq!(
            sighting("creature", Vec3::new(-1.0, 0.0, 1.0), 2.0, 2),
            "Contact! Creature, south-west, 5 meters!"
        );
    }

    /// A friend's radio is heard far at full volume; a yell softer with distance and not beyond `YELL`.
    #[test]
    fn yells_fade_and_radios_carry() {
        assert_eq!(loudness(Side::Friend, 150.0), Some(100));
        assert_eq!(loudness(Side::Friend, 250.0), None);
        assert_eq!(loudness(Side::Enemy, 5.0), Some(100));
        assert_eq!(loudness(Side::Enemy, YELL), Some(20));
        assert!(loudness(Side::Enemy, 30.0).unwrap() < 100);
        assert_eq!(loudness(Side::Neutral, YELL + 1.0), None);
    }

    /// Every call has lines and a name of its own; speakers sound different; the XML is escaped.
    #[test]
    fn calls_and_voices() {
        let mut names: Vec<&str> = Call::ALL.iter().map(|c| c.name()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), Call::ALL.len());
        assert!(
            Call::ALL
                .iter()
                .all(|c| !c.lines().is_empty() && c.gap() > 0.0)
        );
        let voices: std::collections::HashSet<(bool, i32)> = (1..40u32)
            .map(|i| voice_of(Entity::from_raw_u32(i).unwrap()))
            .collect();
        assert!(voices.len() > 10);
        assert!(voices.iter().all(|v| (-6..=6).contains(&v.1)));
        let x = xml("A & <b>", true, -2, 3, 80);
        assert!(x.contains("A &amp; &lt;b&gt;") && x.contains("Gender=Male"));
    }
}
