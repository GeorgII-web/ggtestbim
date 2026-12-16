// Release builds on Windows run without a console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ai;
mod arsenal;
mod artifacts;
mod bands;
mod callouts;
mod calls;
mod carve;
mod clouds;
mod coach;
mod commands;
mod creatures;
mod daylight;
mod deeds;
mod destruction;
mod director;
mod districts;
mod dogs;
mod escort;
mod flashlight;
mod form;
mod game;
mod health;
mod help;
mod hud;
mod knowledge;
mod level;
mod lightsticks;
mod look;
mod loot;
mod mic;
mod optic;
mod params;
mod player;
mod radar;
mod render_scale;
mod rivals;
mod ropes;
mod rules;
mod scope;
mod script;
mod sound;
mod start;
mod supplies;
mod tactics;
mod targets;
mod teleport;
mod textures;
mod tuning;
mod voice;
mod watch;
mod weapon;
mod weather;
mod wilds;
mod world;

use bevy::light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap};
use bevy::prelude::*;

/// Runs the game; the exit code is 0, or for a scripted run (`--script <file>`, `script`) 1 when a check
/// failed and 2 when the command line or the script file is wrong.
fn main() -> AppExit {
    ai::limit_threads();
    if let Err(e) = script::start(std::env::args().skip(1)) {
        eprintln!("ggtestbim: {e}");
        return AppExit::from_code(2);
    }
    // Game sounds at half volume (the watch's voice is the Windows speech synthesizer, at full); a scripted
    // run is silent.
    let volume = if script::on() { 0.0 } else { 0.5 };
    App::new()
        .add_plugins(
            DefaultPlugins
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "ggtestbim".into(),
                        ..script::window()
                    }),
                    ..default()
                })
                .set(bevy::audio::AudioPlugin {
                    global_volume: bevy::audio::GlobalVolume::new(bevy::audio::Volume::Linear(
                        volume,
                    )),
                    ..default()
                }),
        )
        .insert_resource(ClearColor(Color::srgb(0.62, 0.77, 0.93)))
        .insert_resource(GlobalAmbientLight {
            brightness: 300.0,
            ..default()
        })
        .add_plugins((
            level::LevelPlugin,
            player::PlayerPlugin,
            clouds::CloudsPlugin,
            hud::HudPlugin,
            help::HelpPlugin,
            optic::OpticPlugin,
            weapon::WeaponPlugin,
            render_scale::RenderScalePlugin,
            sound::SoundPlugin,
            daylight::DaylightPlugin,
            flashlight::FlashlightPlugin,
            dogs::DogsPlugin,
            health::HealthPlugin,
            radar::RadarPlugin,
        ))
        .add_plugins((
            lightsticks::LightSticksPlugin,
            ropes::RopesPlugin,
            artifacts::ArtifactsPlugin,
            ai::AiPlugin,
            director::DirectorPlugin,
            watch::WatchPlugin,
            voice::VoicePlugin,
            mic::MicPlugin,
            tuning::TuningPlugin,
            rivals::RivalsPlugin,
            game::GamePlugin,
            script::ScriptPlugin,
            targets::TargetsPlugin,
            destruction::DestructionPlugin,
            weather::WeatherPlugin,
        ))
        .add_plugins((
            rules::RulesPlugin,
            calls::CallsPlugin,
            callouts::CalloutsPlugin,
            wilds::WildsPlugin,
            escort::EscortPlugin,
            deeds::DeedsPlugin,
            loot::LootPlugin,
            supplies::SuppliesPlugin,
            bands::BandsPlugin,
            start::StartPlugin,
            districts::DistrictsPlugin,
            coach::CoachPlugin,
            scope::ScopePlugin,
        ))
        // Shadows only near the player (one cascade to 40 m, 1024 map): every cascade draws the world again.
        .insert_resource(DirectionalLightShadowMap { size: 1024 })
        .add_systems(Startup, setup)
        .add_systems(Update, toggle_shadows)
        .run()
}

fn setup(mut commands: Commands) {
    commands.spawn((
        DirectionalLight {
            illuminance: 8000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(30.0, 60.0, 20.0).looking_at(Vec3::ZERO, Vec3::Y),
        // One cascade: blocky shadow edges up close fit the boxes, and the world is drawn once for them.
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 40.0,
            ..default()
        }
        .build(),
    ));
}

/// G switches the sun's shadows off and on (the biggest GPU cost).
fn toggle_shadows(keys: Res<ButtonInput<KeyCode>>, mut sun: Single<&mut DirectionalLight>) {
    if keys.just_pressed(KeyCode::KeyG) {
        sun.shadow_maps_enabled = !sun.shadow_maps_enabled;
    }
}
