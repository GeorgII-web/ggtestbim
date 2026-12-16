//! Scope modules (`ScopePlugin`): the optic (`optic`) grows with the scope boxes the player finds
//! (`supplies::Kind::Scope`): each box adds one module the optic does not have yet, picked at random (`ScopeKit::take`):
//! night vision, heat vision, x-ray and the target readout. V cycles the optic's view through the plain one and the
//! visions it has (named under the lens); a vision works only while the optic is up. The modules stay through a
//! death; a new world (N) takes them away.
//! - Night vision: the picture `NIGHT_EV` stops brighter and grey under a green lens.
//! - Heat vision: the world `HEAT_EV` stops darker and grey under a blue lens; every warm living body glows as a
//!   box of its size (`Mark`, walls hide it). A kind with cold blood (`creatures::BodyField::Cold`: spiders,
//!   snakes, lizards, ants, robots and more) shows no heat and is not seen at all (`Unseen`).
//! - X-ray: every living body as a see-through box in its side's colour drawn over the walls, by a second camera
//!   into the scene image (`XrayCamera`, render layer `XRAY`). The GPU builds a pipeline the first time
//!   something needs it, which takes a moment, so the first `WARM_FOR` seconds draw a speck of each box kind
//!   (`Warm`) and the boxes come up at once later.
//! - Target readout: the living body under the crosshair (one in sight, or behind walls in x-ray) in a panel at
//!   the left of the lens: its picture (`AvatarCamera` draws only that body, layer `AVATAR`, lit by its own
//!   lamp), what it is, its side, health and numbers and its distance (`sheet`).

use bevy::camera::visibility::RenderLayers;
use bevy::camera::{ClearColorConfig, ImageRenderTarget, RenderTarget};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::ColorGrading;
use bevy::transform::TransformSystems;

use crate::dogs::{Dog, Pet};
use crate::level::{Level, Rng, ray_box};
use crate::optic::{LensTint, Optic};
use crate::player::Player;
use crate::rivals::Rival;
use crate::targets::{Killed, Shootable, Side, Sided};
use crate::tuning::Tuning;

pub struct ScopePlugin;

impl Plugin for ScopePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ScopeKit>()
            .add_systems(PostStartup, setup.after(crate::render_scale::setup_scale))
            .add_systems(Update, (switch, grade, label, cool).chain())
            .add_systems(
                PostUpdate,
                (marks, readout).chain().before(TransformSystems::Propagate),
            );
    }
}

/// Night vision brightens the picture this many stops; heat vision darkens it this many.
const NIGHT_EV: f32 = 3.0;
const HEAT_EV: f32 = -1.5;
/// The render layers of the x-ray marks and of the readout's picture.
const XRAY: usize = 1;
const AVATAR: usize = 2;
/// How far the readout finds a body (m).
const READ_RANGE: f32 = 300.0;
/// The readout's picture: its size in pixels, its camera's field of view and the light on the body (lux).
const AVATAR_PX: u32 = 160;
const AVATAR_FOV: f32 = 0.5;
const AVATAR_LUX: f32 = 2500.0;
/// A mark is this much bigger than the body's box, so it covers the body.
const MARK_GROW: f32 = 1.06;
/// How long the warm-up runs (s).
const WARM_FOR: f32 = 3.0;

/// What the optic shows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Vision {
    #[default]
    Plain,
    Night,
    Heat,
    Xray,
}

impl Vision {
    const ALL: [Vision; 4] = [Vision::Plain, Vision::Night, Vision::Heat, Vision::Xray];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Vision::Plain => "plain",
            Vision::Night => "night",
            Vision::Heat => "heat",
            Vision::Xray => "x-ray",
        }
    }
}

/// A module a scope box adds to the optic.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Module {
    Night,
    Heat,
    Xray,
    Readout,
}

impl Module {
    pub(crate) const ALL: [Module; 4] =
        [Module::Night, Module::Heat, Module::Xray, Module::Readout];

    pub(crate) fn word(self) -> &'static str {
        match self {
            Module::Night => "night",
            Module::Heat => "heat",
            Module::Xray => "xray",
            Module::Readout => "readout",
        }
    }

    /// The vision it brings (the readout is none).
    fn vision(self) -> Option<Vision> {
        match self {
            Module::Night => Some(Vision::Night),
            Module::Heat => Some(Vision::Heat),
            Module::Xray => Some(Vision::Xray),
            Module::Readout => None,
        }
    }

    /// What the watch says when a box brings it.
    fn told(self) -> &'static str {
        match self {
            Module::Night => {
                "Scope module: night vision. Right click the optic, V switches its view."
            }
            Module::Heat => {
                "Scope module: heat vision, living bodies glow (cold-blooded ones do not). V in the optic."
            }
            Module::Xray => "Scope module: x-ray, bodies show through walls. V in the optic.",
            Module::Readout => {
                "Scope module: target readout, the optic tells what is under its crosshair."
            }
        }
    }
}

/// The optic's modules, the vision chosen with V, and the dice of the boxes.
#[derive(Resource)]
pub(crate) struct ScopeKit {
    has: [bool; 4],
    pub(crate) vision: Vision,
    rng: Rng,
}

impl Default for ScopeKit {
    fn default() -> Self {
        let clock = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(5, |d| d.as_nanos() as u64);
        ScopeKit {
            has: [false; 4],
            vision: Vision::Plain,
            // A scripted run finds the same modules every time.
            rng: Rng(crate::script::seed().unwrap_or(clock) ^ 0x5C0E),
        }
    }
}

impl ScopeKit {
    pub(crate) fn has(&self, m: Module) -> bool {
        self.has[m as usize]
    }

    /// A scope box: one module the optic does not have yet, at random; what the watch says.
    pub(crate) fn take(&mut self) -> String {
        let missing: Vec<Module> = Module::ALL.into_iter().filter(|m| !self.has(*m)).collect();
        if missing.is_empty() {
            return "Scope box: your optic has every module already.".into();
        }
        let m = missing[self.rng.below(missing.len() as u32) as usize];
        self.has[m as usize] = true;
        m.told().into()
    }

    /// The views V goes through: the plain one and those of the modules.
    fn views(&self) -> Vec<Vision> {
        Vision::ALL
            .into_iter()
            .filter(|v| {
                *v == Vision::Plain
                    || Module::ALL
                        .iter()
                        .any(|m| self.has(*m) && m.vision() == Some(*v))
            })
            .collect()
    }

    /// The next view after the chosen one.
    fn next(&mut self) {
        let views = self.views();
        let at = views.iter().position(|v| *v == self.vision).unwrap_or(0);
        self.vision = views[(at + 1) % views.len()];
    }

    /// No modules again (a new world).
    fn clear(&mut self) {
        self.has = [false; 4];
        self.vision = Vision::Plain;
    }
}

/// The vision on screen: the chosen one while the optic is up.
pub(crate) fn active(kit: &ScopeKit, optic: &Optic) -> Vision {
    if optic.on { kit.vision } else { Vision::Plain }
}

/// The camera that draws the x-ray marks over the scene.
#[derive(Component)]
struct XrayCamera;

/// The camera of the readout's picture, and its lamp.
#[derive(Component)]
struct AvatarCamera;
#[derive(Component)]
struct AvatarLamp;

/// A heat or x-ray box of a body.
#[derive(Component)]
pub(crate) struct Mark(Entity);

/// A speck of the warm-up (`setup`).
#[derive(Component)]
struct Warm;

/// A cold-blooded body hidden in the heat view.
#[derive(Component)]
struct Unseen;

/// The readout panel, its text and the name of the view under the lens.
#[derive(Component)]
struct Panel;
#[derive(Component)]
struct PanelText;
#[derive(Component)]
struct ViewLabel;

/// The body the readout shows (`script` counts it).
#[derive(Resource, Default)]
pub(crate) struct Reading(pub(crate) Option<Entity>);

#[derive(Resource)]
struct ScopeAssets {
    cube: Handle<Mesh>,
    hot: Handle<StandardMaterial>,
    /// X-ray marks: enemy, neutral, friend, pet.
    sides: [Handle<StandardMaterial>; 4],
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
    scale: Res<crate::render_scale::RenderScale>,
    camera: Single<Entity, With<Player>>,
) {
    let see_through = |c: Color| StandardMaterial {
        base_color: c.with_alpha(0.45),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        fog_enabled: false,
        ..default()
    };
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    // Brighter than white and deep orange, so it glows through the darkened, blue heat view (much brighter
    // and the tone mapping bleaches it pale).
    let hot = materials.add(StandardMaterial {
        base_color: Color::linear_rgb(3.0, 0.8, 0.0),
        unlit: true,
        fog_enabled: false,
        ..default()
    });
    let sides = [
        Color::srgb(1.0, 0.2, 0.15),
        Color::srgb(1.0, 0.85, 0.2),
        Color::srgb(0.3, 1.0, 0.4),
        Color::srgb(0.3, 0.8, 1.0),
    ]
    .map(|c| materials.add(see_through(c)));
    commands.insert_resource(ScopeAssets {
        cube: cube.clone(),
        hot: hot.clone(),
        sides: sides.clone(),
    });
    commands.init_resource::<Reading>();
    commands.entity(*camera).insert(ColorGrading::default());
    // The x-ray camera rides on the player's view and draws into the same scene image after it, over it.
    let xray = commands
        .spawn((
            Camera3d::default(),
            Camera {
                order: 1,
                // On for the warm-up (`cool` rests it).
                is_active: true,
                clear_color: ClearColorConfig::None,
                ..default()
            },
            RenderTarget::Image(ImageRenderTarget {
                handle: scale.image(),
                scale_factor: 1.0,
            }),
            Msaa::Off,
            RenderLayers::layer(XRAY),
            Transform::IDENTITY,
            XrayCamera,
        ))
        .id();
    commands.entity(*camera).add_child(xray);
    // The warm-up: a see-through box before the x-ray camera and a hot one before the player's, too small to
    // show, so the GPU builds their pipelines at the start (built on first use, the first boxes came late).
    let speck = |m: Handle<StandardMaterial>| {
        (
            Mesh3d(cube.clone()),
            MeshMaterial3d(m),
            Transform::from_xyz(0.0, 0.0, -1.0).with_scale(Vec3::splat(1e-4)),
            NotShadowCaster,
            Warm,
        )
    };
    commands
        .entity(xray)
        .with_child((speck(sides[0].clone()), RenderLayers::layer(XRAY)));
    commands.entity(*camera).with_child(speck(hot.clone()));
    // The readout's picture: only the body on the `AVATAR` layer, before the scene.
    let picture = images.add(Image::new_target_texture(
        AVATAR_PX,
        AVATAR_PX,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    commands.spawn((
        Camera3d::default(),
        Camera {
            order: -1,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::srgb(0.02, 0.06, 0.04)),
            ..default()
        },
        RenderTarget::Image(ImageRenderTarget {
            handle: picture.clone(),
            scale_factor: 1.0,
        }),
        Projection::Perspective(PerspectiveProjection {
            fov: AVATAR_FOV,
            ..default()
        }),
        Msaa::Off,
        RenderLayers::layer(AVATAR),
        AvatarCamera,
        children![(
            PointLight {
                intensity: 0.0,
                range: 60.0,
                shadow_maps_enabled: false,
                ..default()
            },
            RenderLayers::layer(AVATAR),
            AvatarLamp,
        )],
    ));
    let text = |size: f32| TextFont {
        font_size: FontSize::Px(size),
        ..default()
    };
    let green = TextColor(Color::srgb(0.6, 1.0, 0.7));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(16.0),
            top: Val::Percent(14.0),
            width: Val::Px(230.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(6.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.0, 0.06, 0.03, 0.8)),
        Visibility::Hidden,
        Panel,
        children![
            (
                ImageNode::new(picture),
                Node {
                    width: Val::Px(AVATAR_PX as f32),
                    height: Val::Px(AVATAR_PX as f32),
                    ..default()
                },
            ),
            (Text::new(""), text(15.0), green, PanelText),
        ],
    ));
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: Val::Percent(100.0),
            bottom: Val::Percent(8.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        Visibility::Hidden,
        ViewLabel,
        children![(Text::new(""), text(16.0), green)],
    ));
}

/// V in the optic: the next view; N (a new world): no modules again.
fn switch(keys: Res<ButtonInput<KeyCode>>, optic: Res<Optic>, mut kit: ResMut<ScopeKit>) {
    if keys.just_pressed(KeyCode::KeyN) {
        kit.clear();
    }
    if optic.on && keys.just_pressed(KeyCode::KeyV) {
        kit.next();
    }
}

/// The colour grading of the view and the lens tint for the vision on screen, the x-ray camera on with x-ray
/// (seeing what the player's camera sees at its zoom).
#[allow(clippy::type_complexity)]
fn grade(
    kit: Res<ScopeKit>,
    optic: Res<Optic>,
    mut last: Local<Vision>,
    mut view: Single<(&mut ColorGrading, &Projection), With<Player>>,
    mut xray: Single<(&mut Camera, &mut Projection), (With<XrayCamera>, Without<Player>)>,
    mut tint: Single<(&mut BackgroundColor, &mut Visibility), With<LensTint>>,
) {
    let vision = active(&kit, &optic);
    let (grading, projection) = &mut *view;
    if vision == Vision::Xray {
        *xray.1 = (*projection).clone();
    }
    if vision == *last {
        return;
    }
    *last = vision;
    let mut g = ColorGrading::default();
    let lens = match vision {
        Vision::Plain | Vision::Xray => None,
        Vision::Night => {
            g.global.exposure = NIGHT_EV;
            g.global.post_saturation = 0.0;
            Some(Color::srgba(0.15, 1.0, 0.25, 0.32))
        }
        Vision::Heat => {
            // The dark world grey, the glowing bodies keep their colour: all but the brightest is shadows and
            // midtones here, and only those lose their colour.
            g.global.exposure = HEAT_EV;
            g.global.midtones_range = 0.02..0.12;
            g.shadows.saturation = 0.0;
            g.midtones.saturation = 0.0;
            Some(Color::srgba(0.1, 0.2, 0.9, 0.06))
        }
    };
    **grading = g;
    xray.0.is_active = vision == Vision::Xray;
    let (color, shown) = &mut *tint;
    color.0 = lens.unwrap_or(Color::NONE);
    **shown = if lens.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
}

/// The end of the warm-up: the specks go, the x-ray camera rests until x-ray is on.
fn cool(
    mut commands: Commands,
    time: Res<Time>,
    kit: Res<ScopeKit>,
    optic: Res<Optic>,
    warm: Query<Entity, With<Warm>>,
    mut xray: Single<&mut Camera, With<XrayCamera>>,
) {
    if warm.is_empty() || time.elapsed_secs() < WARM_FOR {
        return;
    }
    for e in &warm {
        commands.entity(e).despawn();
    }
    xray.is_active = active(&kit, &optic) == Vision::Xray;
}

/// The views under the lens while the optic is up and has a vision: the one on screen in brackets.
fn label(
    kit: Res<ScopeKit>,
    optic: Res<Optic>,
    mut node: Single<(&mut Visibility, &Children), With<ViewLabel>>,
    mut texts: Query<&mut Text>,
) {
    let views = kit.views();
    let shown = optic.on && views.len() > 1;
    let v = if shown {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if *node.0 != v {
        *node.0 = v;
    }
    if !shown {
        return;
    }
    let line = views
        .iter()
        .map(|w| {
            if *w == kit.vision {
                format!("[{}]", w.word())
            } else {
                w.word().to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("  ");
    if let Some(mut t) = node.1.first().and_then(|c| texts.get_mut(*c).ok())
        && t.0 != format!("V  {line}")
    {
        t.0 = format!("V  {line}");
    }
}

/// The kind of a creature by its name (a pet's kind may be one of its own).
fn kind_named<'a>(t: &'a Tuning, name: &str) -> Option<&'a crate::creatures::Kind> {
    t.kinds()
        .iter()
        .find(|k| k.name == name)
        .or_else(|| Some(t.pet_kind()).filter(|k| k.name == name))
}

/// Whether a creature has cold blood (other players are warm).
fn cold(t: &Tuning, dog: Option<&Dog>) -> bool {
    dog.and_then(|d| kind_named(t, d.kind()))
        .is_some_and(|k| k.body.cold())
}

/// Heat vision: a glowing box on every warm living body, the cold-blooded ones hidden; x-ray: a see-through box
/// in its side's colour on every living body, on the x-ray camera's layer. Other views: no marks, every body
/// seen again.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn marks(
    mut commands: Commands,
    kit: Res<ScopeKit>,
    optic: Res<Optic>,
    tuning: Res<Tuning>,
    assets: Res<ScopeAssets>,
    mut last: Local<Vision>,
    mut bodies: Query<
        (
            Entity,
            &Transform,
            &Shootable,
            &Sided,
            Option<&Dog>,
            Has<Pet>,
            Has<Killed>,
            Has<Unseen>,
            &mut Visibility,
        ),
        Without<Mark>,
    >,
    mut marks: Query<
        (
            Entity,
            &Mark,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<Shootable>,
    >,
) {
    let vision = active(&kit, &optic);
    let changed = vision != *last;
    *last = vision;
    let mut have: std::collections::HashMap<Entity, Entity> = std::collections::HashMap::new();
    for (e, mark, ..) in &marks {
        if changed {
            commands.entity(e).despawn();
        } else {
            have.insert(mark.0, e);
        }
    }
    for (e, tf, body, sided, dog, pet, dead, unseen, mut vis) in &mut bodies {
        let hide = vision == Vision::Heat && !dead && cold(&tuning, dog);
        if hide && !unseen {
            commands.entity(e).insert(Unseen);
            *vis = Visibility::Hidden;
        } else if !hide && unseen {
            commands.entity(e).remove::<Unseen>();
            *vis = Visibility::Inherited;
        }
        let material = match vision {
            _ if dead => None,
            Vision::Heat if !hide => Some(assets.hot.clone()),
            Vision::Xray => Some(
                assets.sides[match (pet, sided.side) {
                    (true, _) => 3,
                    (_, Side::Enemy) => 0,
                    (_, Side::Neutral) => 1,
                    (_, Side::Friend) => 2,
                }]
                .clone(),
            ),
            _ => None,
        };
        let mark = have.remove(&e);
        let Some(material) = material else {
            if let Some(m) = mark {
                commands.entity(m).despawn();
            }
            continue;
        };
        let bx = body.aabb(tf.translation);
        let place = Transform::from_translation((bx.min + bx.max) * 0.5)
            .with_scale((bx.max - bx.min).max(Vec3::splat(0.05)) * MARK_GROW);
        match mark.and_then(|m| marks.get_mut(m).ok()) {
            Some((_, _, mut at, mut mat)) => {
                *at = place;
                if mat.0 != material {
                    mat.0 = material;
                }
            }
            None => {
                let mut m = commands.spawn((
                    Mesh3d(assets.cube.clone()),
                    MeshMaterial3d(material),
                    place,
                    NotShadowCaster,
                    Mark(e),
                ));
                if vision == Vision::Xray {
                    m.insert(RenderLayers::layer(XRAY));
                }
            }
        }
    }
    // Marks of bodies that are gone.
    for m in have.into_values() {
        commands.entity(m).despawn();
    }
}

/// What the readout says of a body.
pub(crate) struct Sheet<'a> {
    pub(crate) name: String,
    pub(crate) side: Side,
    pub(crate) pet: bool,
    pub(crate) hunts: bool,
    pub(crate) hp: f32,
    pub(crate) max_hp: f32,
    pub(crate) distance: f32,
    /// A creature's kind and own size, or none for another player.
    pub(crate) kind: Option<(&'a crate::creatures::Kind, f32)>,
    /// Another player's weapon (none: the sidearm) and its aim, speed and smartness.
    pub(crate) player: Option<(Option<&'a str>, [f32; 3])>,
}

/// The readout's lines.
pub(crate) fn sheet(s: &Sheet) -> String {
    let side = match (s.pet, s.side) {
        (true, _) => "your pet",
        (_, Side::Enemy) => "enemy",
        (_, Side::Neutral) => "neutral",
        (_, Side::Friend) => "friend",
    };
    let mut lines = vec![
        s.name.to_uppercase(),
        if s.hunts {
            format!("{side}, hunting")
        } else {
            side.to_string()
        },
        format!("health {:.0} / {:.0}", s.hp.max(0.0), s.max_hp),
    ];
    if let Some((k, own)) = s.kind {
        lines.push(format!("size {:.1}   speed {:.1}", k.size * own, k.speed));
        lines.push(format!("bite {:.1}   sight {:.1}", k.bite, k.sight));
        lines.push(format!(
            "smart {:.1}   {}",
            k.smart,
            if k.body.cold() {
                "cold-blooded"
            } else {
                "warm"
            }
        ));
    }
    if let Some((weapon, [aim, speed, smart])) = s.player {
        lines.push(format!("weapon: {}", weapon.unwrap_or("sidearm")));
        lines.push(format!(
            "aim {aim:.2}   speed {speed:.1}   smart {smart:.1}"
        ));
    }
    lines.push(format!("{:.0} m away", s.distance));
    lines.join("\n")
}

/// The readout: with its module and the optic up, the nearest living body the crosshair is on (walls stop the
/// look but in x-ray; a hidden cold one is not seen) in the panel, its picture by the avatar camera from the
/// player's side of it.
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn readout(
    mut commands: Commands,
    kit: Res<ScopeKit>,
    optic: Res<Optic>,
    tuning: Res<Tuning>,
    level: Res<Level>,
    mut reading: ResMut<Reading>,
    view: Single<&Transform, (With<Player>, Without<AvatarCamera>)>,
    bodies: Query<
        (
            Entity,
            &Transform,
            &Shootable,
            &Sided,
            Option<&Dog>,
            Option<&Rival>,
            Has<Pet>,
            Option<&Children>,
        ),
        (Without<Killed>, Without<Unseen>, Without<AvatarCamera>),
    >,
    children: Query<&Children>,
    layered: Query<(), With<RenderLayers>>,
    mut avatar: Single<(&mut Camera, &mut Transform), (With<AvatarCamera>, Without<Player>)>,
    mut lamp: Single<&mut PointLight, With<AvatarLamp>>,
    mut panel: Single<&mut Visibility, With<Panel>>,
    mut text: Single<&mut Text, With<PanelText>>,
) {
    let vision = active(&kit, &optic);
    let target = if optic.on && kit.has(Module::Readout) {
        let (o, dir) = (view.translation, view.forward().as_vec3());
        let reach = if vision == Vision::Xray {
            READ_RANGE
        } else {
            level
                .raycast(o, dir, READ_RANGE)
                .map_or(READ_RANGE, |h| h.0)
        };
        bodies
            .iter()
            .filter_map(|b| ray_box(o, dir, reach, &b.2.aabb(b.1.translation)).map(|h| (h.0, b)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    } else {
        None
    };
    let now = target.as_ref().map(|t| t.1.0);
    // The picture shows only the body read: its parts on the avatar layer too, the last one's taken off.
    if reading.0 != now
        && let Some(old) = reading.0
        && let Ok(parts) = children.get(old)
    {
        for c in parts {
            if let Ok(mut ec) = commands.get_entity(*c) {
                ec.remove::<RenderLayers>();
            }
        }
    }
    reading.0 = now;
    let shown = if target.is_some() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    if **panel != shown {
        **panel = shown;
    }
    avatar.0.is_active = target.is_some();
    let Some((distance, (_, tf, body, sided, dog, rival, pet, parts))) = target else {
        return;
    };
    for c in parts.into_iter().flatten() {
        if layered.get(*c).is_err() {
            commands
                .entity(*c)
                .insert(RenderLayers::from_layers(&[0, AVATAR]));
        }
    }
    let center = body.center(tf.translation);
    let size = (body.height - body.base).max(body.half * 2.0);
    let back = (view.translation - center).normalize_or(Vec3::Z);
    let off = size * 0.62 / (AVATAR_FOV * 0.5).tan();
    *avatar.1 = Transform::from_translation(center + back * off).looking_at(center, Vec3::Y);
    lamp.intensity = AVATAR_LUX * 4.0 * std::f32::consts::PI * off * off;
    lamp.range = off * 3.0;
    let kind = dog.and_then(|d| kind_named(&tuning, d.kind()).map(|k| (k, d.size())));
    let said = sheet(&Sheet {
        name: match (dog, rival) {
            (Some(d), _) => d.kind().to_string(),
            (_, Some(r)) => format!("player, {}", r.role.name()),
            _ => "body".into(),
        },
        side: sided.side,
        pet,
        hunts: sided.hunts,
        hp: body.hp,
        max_hp: dog
            .map(|d| d.max_hp())
            .or(rival.map(|r| r.max_hp()))
            .unwrap_or(body.hp),
        distance,
        kind,
        player: rival.map(|r| (r.weapon_name(), r.traits())),
    });
    if text.0 != said {
        text.0 = said;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every box brings a module not had yet until all four are there; V goes through the plain view and the
    /// visions had, the readout brings none; a new world takes them away.
    #[test]
    fn boxes_bring_modules_and_v_cycles() {
        let mut kit = ScopeKit::default();
        assert_eq!(kit.views(), vec![Vision::Plain]);
        let told: Vec<String> = (0..4).map(|_| kit.take()).collect();
        assert!(kit.has.iter().all(|h| *h));
        for m in Module::ALL {
            assert!(told.iter().any(|t| t == m.told()), "{m:?}");
        }
        assert!(kit.take().contains("every module"));
        assert_eq!(kit.views(), Vision::ALL.to_vec());
        for v in [Vision::Night, Vision::Heat, Vision::Xray, Vision::Plain] {
            kit.next();
            assert_eq!(kit.vision, v);
        }
        kit.has = [false, true, false, true];
        assert_eq!(kit.views(), vec![Vision::Plain, Vision::Heat]);
        kit.next();
        assert_eq!(kit.vision, Vision::Heat);
        kit.clear();
        assert!(kit.has.iter().all(|h| !*h) && kit.vision == Vision::Plain);
    }

    /// The readout: a creature's kind numbers and blood, another player's weapon and traits, both with side,
    /// health and distance.
    #[test]
    fn readout_lines() {
        let mut kind = crate::creatures::Kind::preset(crate::creatures::Species::Spider);
        kind.speed = 1.5;
        let spider = sheet(&Sheet {
            name: "spider".into(),
            side: Side::Enemy,
            pet: false,
            hunts: true,
            hp: 30.4,
            max_hp: 60.0,
            distance: 42.2,
            kind: Some((&kind, 2.0)),
            player: None,
        });
        assert!(
            spider.starts_with("SPIDER\nenemy, hunting\nhealth 30 / 60\n"),
            "{spider}"
        );
        assert!(
            spider.contains("speed 1.5") && spider.contains("cold-blooded"),
            "{spider}"
        );
        assert!(spider.ends_with("42 m away"), "{spider}");
        let player = sheet(&Sheet {
            name: "player, sniper".into(),
            side: Side::Friend,
            pet: false,
            hunts: false,
            hp: 100.0,
            max_hp: 100.0,
            distance: 7.0,
            kind: None,
            player: Some((None, [0.5, 1.2, 0.8])),
        });
        assert!(
            player.contains("\nfriend\n") && player.contains("weapon: sidearm"),
            "{player}"
        );
        assert!(player.contains("aim 0.50"), "{player}");
    }
}
