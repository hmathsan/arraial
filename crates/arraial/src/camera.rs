//! Câmera de maquete.
//!
//! Controles:
//! - deslocar: WASD ou setas; arrastar com o botão do meio
//! - girar e inclinar: Q/E e R/F; arrastar com o botão direito
//! - aproximar e afastar: roda do mouse; Z/X
//!
//! O botão esquerdo fica livre para marcar o mapa.

use std::f32::consts::FRAC_PI_2;

use bevy::input::mouse::{
    AccumulatedMouseMotion, AccumulatedMouseScroll, MouseScrollPixelsPerLine,
};
use bevy::light::CascadeShadowConfigBuilder;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode, calculate_focal_length};
use bevy::prelude::*;
use bevy::render::view::Msaa;
use bevy::window::PrimaryWindow;
use serde::Deserialize;

/// Metade do lado do mapa de desenvolvimento (128 x 128 m, centrado na origem).
pub const MAP_HALF: f32 = 64.0;

/// Ver `assets/config/camera.ron`. Ângulos em graus.
#[derive(Resource, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct CameraKnobs {
    pub pan_speed: f32,
    pub orbit_speed: f32,
    pub mouse_orbit_speed: f32,
    pub zoom_speed: f32,
    pub smoothing: f32,
    pub min_distance: f32,
    pub max_distance: f32,
    pub min_pitch: f32,
    pub max_pitch: f32,
    pub fov: f32,
    pub aperture: f32,
}

impl Default for CameraKnobs {
    fn default() -> Self {
        Self {
            pan_speed: 0.8,
            orbit_speed: 90.0,
            mouse_orbit_speed: 0.3,
            zoom_speed: 0.15,
            smoothing: 0.12,
            min_distance: 6.0,
            max_distance: 150.0,
            min_pitch: 20.0,
            max_pitch: 70.0,
            fov: 30.0,
            aperture: 0.08,
        }
    }
}

pub fn validate(k: &CameraKnobs) -> Result<(), String> {
    // `contains` é falso para NaN.
    let check = |name: &str, value: f32, min: f32, max: f32| {
        (min..=max)
            .contains(&value)
            .then_some(())
            .ok_or_else(|| format!("{name} = {value} fora de {min}..={max}"))
    };
    check("pan_speed", k.pan_speed, 0.0, 100.0)?;
    check("orbit_speed", k.orbit_speed, 0.0, 1000.0)?;
    check("mouse_orbit_speed", k.mouse_orbit_speed, 0.0, 10.0)?;
    check("zoom_speed", k.zoom_speed, 0.0, 0.9)?;
    check("smoothing", k.smoothing, 0.0, 2.0)?;
    check("min_distance", k.min_distance, 1.0, 1000.0)?;
    check("max_distance", k.max_distance, k.min_distance, 1000.0)?;
    check("min_pitch", k.min_pitch, 5.0, 89.0)?;
    check("max_pitch", k.max_pitch, k.min_pitch, 89.0)?;
    check("fov", k.fov, 5.0, 100.0)?;
    check("aperture", k.aperture, 0.0, 0.2)
}

/// Estado da câmera: para onde olha e de onde. `focus` é (x, z) no chão, que fica em `height`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub focus: Vec2,
    pub height: f32,
    /// Radianos.
    pub yaw: f32,
    /// Radianos acima do horizonte.
    pub pitch: f32,
    pub distance: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            focus: Vec2::ZERO,
            height: 0.0,
            yaw: 0.6,
            pitch: 40_f32.to_radians(),
            distance: 45.0,
        }
    }
}

impl Pose {
    pub fn clamped(self, k: &CameraKnobs) -> Self {
        Self {
            focus: self
                .focus
                .clamp(Vec2::splat(-MAP_HALF), Vec2::splat(MAP_HALF)),
            height: self.height,
            yaw: self.yaw,
            pitch: self
                .pitch
                .clamp(k.min_pitch.to_radians(), k.max_pitch.to_radians()),
            distance: self.distance.clamp(k.min_distance, k.max_distance),
        }
    }

    /// Aproxima de `target` de forma independente da taxa de quadros.
    pub fn approach(self, target: Self, dt: f32, smoothing: f32) -> Self {
        let t = if smoothing > 0.0 {
            1.0 - (-dt / smoothing).exp()
        } else {
            1.0
        };
        Self {
            focus: self.focus.lerp(target.focus, t),
            height: self.height.lerp(target.height, t),
            yaw: self.yaw.lerp(target.yaw, t),
            pitch: self.pitch.lerp(target.pitch, t),
            distance: self.distance.lerp(target.distance, t),
        }
    }

    pub fn transform(self) -> Transform {
        let focus = Vec3::new(self.focus.x, self.height, self.focus.y);
        let rotation = Quat::from_euler(EulerRot::YXZ, self.yaw, -self.pitch.min(FRAC_PI_2), 0.0);
        Transform {
            translation: focus + rotation * Vec3::Z * self.distance,
            rotation,
            ..default()
        }
    }

    /// Desloca o foco: `right` e `forward` em metros, relativos ao giro da câmera.
    pub fn pan(&mut self, right: f32, forward: f32) {
        let (sin, cos) = self.yaw.sin_cos();
        self.focus += Vec2::new(cos, -sin) * right + Vec2::new(-sin, -cos) * forward;
    }
}

/// `current` é o que se vê; `target` é o que a entrada pede.
#[derive(Resource, Default)]
pub struct CameraState {
    pub current: Pose,
    pub target: Pose,
}

/// Efeitos ligados. O modo de medição desliga um por vez.
#[derive(Resource, Clone, Copy, PartialEq)]
pub struct Effects {
    pub shadows: bool,
    pub dof: bool,
    pub aa: bool,
    /// Luz indireta e oclusão: só a cena de voxels tem (core-03).
    pub gi: bool,
    pub ao: bool,
    /// O que se move, na cena `nature` (core-12).
    pub grass: bool,
    pub trees: bool,
    pub water: bool,
}

impl Default for Effects {
    fn default() -> Self {
        Self {
            shadows: true,
            dof: true,
            aa: true,
            gi: true,
            ao: true,
            grass: true,
            trees: true,
            water: true,
        }
    }
}

/// Sistemas que escrevem o `CameraState`; a câmera é aplicada depois deles.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CameraControl;

const SENSOR_HEIGHT: f32 = 0.01866;

/// f-stop que mantém o mesmo visual de maquete em qualquer distância.
///
/// Com abertura física fixa o desfoque some ao afastar. Aqui o diâmetro do círculo de
/// confusão, em frações da altura da tela, é `aperture * |d - foco| / d`.
fn f_stops(aperture: f32, fov: f32, focal_distance: f32) -> f32 {
    let f = calculate_focal_length(SENSOR_HEIGHT, fov);
    f * f / (SENSOR_HEIGHT * aperture * (focal_distance - f))
}

fn depth_of_field(k: &CameraKnobs, distance: f32) -> DepthOfField {
    DepthOfField {
        mode: DepthOfFieldMode::Gaussian,
        focal_distance: distance,
        sensor_height: SENSOR_HEIGHT,
        aperture_f_stops: f_stops(k.aperture, k.fov.to_radians(), distance),
        // Finito: com o infinito padrão o céu vira NaN no shader.
        max_depth: distance * 20.0,
        ..default()
    }
}

pub struct CameraPlugin;

impl Plugin for CameraPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraState>()
            .init_resource::<Effects>()
            // Sem isto as sombras do sol ficam quase pretas.
            .insert_resource(GlobalAmbientLight {
                brightness: 800.0,
                ..default()
            })
            .add_systems(Startup, spawn)
            .add_systems(Update, apply.after(CameraControl));
    }
}

/// Entrada do jogador; o modo de medição não a adiciona.
pub fn input_plugin(app: &mut App) {
    app.add_systems(Update, control.in_set(CameraControl));
}

fn spawn(mut commands: Commands, effects: Res<Effects>) {
    commands.spawn((
        Camera3d::default(),
        if effects.aa { Msaa::Sample4 } else { Msaa::Off },
        Projection::Perspective(PerspectiveProjection::default()),
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: light_consts::lux::AMBIENT_DAYLIGHT,
            shadow_maps_enabled: effects.shadows,
            ..default()
        },
        // Cobre o mapa inteiro visto da distância máxima.
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 20.0,
            maximum_distance: 300.0,
            ..default()
        }
        .build(),
        Transform::from_xyz(0.5, 1.0, 0.3).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

#[allow(clippy::too_many_arguments)]
fn control(
    mut state: ResMut<CameraState>,
    k: Res<CameraKnobs>,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    scroll_unit: Res<MouseScrollPixelsPerLine>,
    window: Query<&Window, With<PrimaryWindow>>,
) {
    let dt = time.delta_secs();
    let axis = |negative: &[KeyCode], positive: &[KeyCode]| {
        f32::from(keys.any_pressed(positive.iter().copied()))
            - f32::from(keys.any_pressed(negative.iter().copied()))
    };
    let mut target = state.target;

    let right = axis(
        &[KeyCode::KeyA, KeyCode::ArrowLeft],
        &[KeyCode::KeyD, KeyCode::ArrowRight],
    );
    let forward = axis(
        &[KeyCode::KeyS, KeyCode::ArrowDown],
        &[KeyCode::KeyW, KeyCode::ArrowUp],
    );
    let step = k.pan_speed * target.distance * dt;
    let pan = Vec2::new(right, forward).normalize_or_zero() * step;
    target.pan(pan.x, pan.y);

    target.yaw += axis(&[KeyCode::KeyQ], &[KeyCode::KeyE]) * k.orbit_speed.to_radians() * dt;
    target.pitch += axis(&[KeyCode::KeyF], &[KeyCode::KeyR]) * k.orbit_speed.to_radians() * dt;

    // Deslocamentos do mouse já são por quadro: não multiplicar por dt.
    if buttons.pressed(MouseButton::Right) {
        let speed = k.mouse_orbit_speed.to_radians();
        target.yaw -= motion.delta.x * speed;
        target.pitch += motion.delta.y * speed;
    }
    let height = window.single().map_or(0.0, Window::height);
    if buttons.pressed(MouseButton::Middle) && height > 0.0 {
        // Metros por pixel no ponto de foco: o chão acompanha o cursor.
        let scale = 2.0 * target.distance * (k.fov.to_radians() / 2.0).tan() / height;
        target.pan(
            -motion.delta.x * scale,
            motion.delta.y * scale / target.pitch.sin(),
        );
    }

    // Roda: passos; Z/X: seis passos por segundo.
    let notches =
        scroll.to_lines(&scroll_unit).delta.y + axis(&[KeyCode::KeyX], &[KeyCode::KeyZ]) * 6.0 * dt;
    target.distance *= (1.0 - k.zoom_speed).powf(notches);

    state.target = target.clamped(&k);
}

pub fn apply(
    mut commands: Commands,
    mut state: ResMut<CameraState>,
    k: Res<CameraKnobs>,
    effects: Res<Effects>,
    time: Res<Time>,
    camera: Single<(Entity, &mut Transform, &mut Projection), With<Camera3d>>,
) {
    // Limita a cada quadro: os limites mudam quando o arquivo é recarregado.
    state.target = state.target.clamped(&k);
    state.current = state
        .current
        .approach(state.target, time.delta_secs(), k.smoothing)
        .clamped(&k);

    let (entity, mut transform, mut projection) = camera.into_inner();
    *transform = state.current.transform();
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.fov = k.fov.to_radians();
    }
    if effects.dof && k.aperture > 0.0 {
        commands
            .entity(entity)
            .insert(depth_of_field(&k, state.current.distance));
    } else {
        commands.entity(entity).remove::<DepthOfField>();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wild() -> Pose {
        Pose {
            focus: Vec2::new(1e4, -1e4),
            height: 0.0,
            yaw: 50.0,
            pitch: -3.0,
            distance: -10.0,
        }
    }

    #[test]
    fn limits_hold() {
        let k = CameraKnobs::default();
        let low = wild().clamped(&k);
        assert_eq!(low.focus, Vec2::new(MAP_HALF, -MAP_HALF));
        assert_eq!(low.pitch, k.min_pitch.to_radians());
        assert_eq!(low.distance, k.min_distance);
        let high = Pose {
            pitch: 3.0,
            distance: 1e6,
            ..wild()
        }
        .clamped(&k);
        assert_eq!(high.pitch, k.max_pitch.to_radians());
        assert_eq!(high.distance, k.max_distance);
        // Nunca atravessa o chão, mesmo no pior caso permitido.
        let worst = CameraKnobs {
            min_distance: 1.0,
            min_pitch: 5.0,
            ..k
        };
        assert!(validate(&worst).is_ok());
        assert!(wild().clamped(&worst).transform().translation.y > 0.0);
    }

    #[test]
    fn camera_looks_at_focus() {
        let pose = Pose {
            focus: Vec2::new(3.0, -7.0),
            ..default()
        };
        let t = pose.transform();
        let hit = t.translation + t.forward() * pose.distance;
        assert!(hit.abs_diff_eq(Vec3::new(3.0, 0.0, -7.0), 1e-3), "{hit}");
        // "Para a frente" afasta o foco da câmera; "direita" é a direita da tela.
        let mut moved = pose;
        moved.pan(1.0, 0.0);
        assert!((moved.focus - pose.focus).dot(t.right().xz()) > 0.99);
        let mut moved = pose;
        moved.pan(0.0, 1.0);
        assert!((moved.focus - pose.focus).dot(t.forward().xz()) > 0.0);
    }

    #[test]
    fn smoothing_is_frame_rate_independent() {
        let (a, b) = (Pose::default(), wild().clamped(&CameraKnobs::default()));
        let one = a.approach(b, 0.1, 0.12);
        let many = (0..10).fold(a, |p, _| p.approach(b, 0.01, 0.12));
        assert!((one.distance - many.distance).abs() < 1e-3);
        assert!(one.focus.abs_diff_eq(many.focus, 1e-3));
        assert_eq!(a.approach(b, 0.001, 0.0).distance, b.distance);
    }

    #[test]
    fn blur_does_not_fade_with_distance() {
        let k = CameraKnobs::default();
        // Mesma conta do shader, para um ponto 30% atrás do foco.
        let blur = |distance: f32| {
            let dof = depth_of_field(&k, distance);
            let f = calculate_focal_length(SENSOR_HEIGHT, k.fov.to_radians());
            let depth = distance * 1.3;
            f * f / (SENSOR_HEIGHT * dof.aperture_f_stops) * (depth - distance)
                / (depth * (distance - f))
        };
        let expected = k.aperture * 0.3 / 1.3;
        for distance in [1.0, k.min_distance, k.max_distance] {
            assert!((blur(distance) - expected).abs() < 1e-5, "{distance}");
        }
    }

    #[test]
    fn bad_knobs_are_rejected_and_shipped_file_is_valid() {
        let file = include_str!("../../../assets/config/camera.ron");
        crate::knobs::parse::<CameraKnobs>(file, validate).unwrap();
        for bad in [
            "(min_distance: 50.0, max_distance: 10.0)",
            "(min_pitch: 80.0, max_pitch: 30.0)",
            "(fov: NaN)",
            "(smoothing: inf)",
            "(min_distance: 0.0)",
        ] {
            assert!(
                crate::knobs::parse::<CameraKnobs>(bad, validate).is_err(),
                "{bad}"
            );
        }
    }
}
