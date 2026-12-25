//! Arraial.
//!
//! `arraial [--scene <cena>]` abre o jogo;
//! `arraial --measure <cena> [--without shadows|dof|aa|gi|ao]...` mede e grava um relatório.

mod builder;
mod camera;
mod knobs;
mod measure;
mod scene;

use bevy::prelude::*;

use scene::{ReportLines, Scene, SceneReady};

/// Cenas disponíveis. Uma entrada nova aqui basta.
const SCENES: &[Scene] = &[
    Scene {
        name: "empty",
        setup: scene::empty,
    },
    Scene {
        name: "voxels",
        setup: scene::voxels,
    },
    Scene {
        name: "map",
        setup: scene::map,
    },
    Scene {
        name: "streets",
        setup: scene::streets,
    },
    Scene {
        name: "lots",
        setup: scene::lots,
    },
    Scene {
        name: "village",
        setup: scene::village,
    },
    Scene {
        name: "drag",
        setup: scene::drag,
    },
];

struct Args {
    scene: &'static Scene,
    measure: bool,
    effects: camera::Effects,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut name = "map".to_owned();
    let mut measure = false;
    let mut effects = camera::Effects::default();
    while let Some(flag) = args.next() {
        let value = args.next().ok_or(format!("falta o valor de {flag}"))?;
        match flag.as_str() {
            "--scene" => name = value,
            "--measure" => (name, measure) = (value, true),
            "--without" => match value.as_str() {
                "shadows" => effects.shadows = false,
                "dof" => effects.dof = false,
                "aa" => effects.aa = false,
                "gi" => effects.gi = false,
                "ao" => effects.ao = false,
                _ => {
                    return Err(format!(
                        "efeito desconhecido: {value} (shadows, dof, aa, gi, ao)"
                    ));
                }
            },
            _ => return Err(format!("argumento desconhecido: {flag}")),
        }
    }
    let scene = SCENES.iter().find(|s| s.name == name).ok_or_else(|| {
        let known: Vec<_> = SCENES.iter().map(|s| s.name).collect();
        format!("cena desconhecida: {name} (cenas: {})", known.join(", "))
    })?;
    if !measure && effects != camera::Effects::default() {
        return Err("--without só vale com --measure".into());
    }
    Ok(Args {
        scene,
        measure,
        effects,
    })
}

fn main() -> AppExit {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(args) => args,
        Err(e) => {
            eprintln!("arraial: {e}");
            return AppExit::from_code(2);
        }
    };

    let mut window = Window {
        title: "Arraial".into(),
        ..default()
    };
    if args.measure {
        measure::configure_window(&mut window);
    }

    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin {
        primary_window: Some(window),
        ..default()
    }))
    .add_plugins(
        knobs::KnobsPlugin::<camera::CameraKnobs>::new("assets/config/camera.ron")
            .validated(camera::validate),
    )
    .add_plugins(camera::CameraPlugin)
    .insert_resource(args.effects)
    .insert_resource(SceneReady(true))
    .init_resource::<ReportLines>();
    (args.scene.setup)(&mut app);

    if args.measure {
        app.add_plugins(measure::MeasurePlugin {
            scene: args.scene.name,
        });
    } else {
        app.add_plugins((camera::input_plugin, builder::input_plugin))
            .add_systems(Update, scene::light_keys);
    }
    app.run()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Args, String> {
        parse_args(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn arguments() {
        assert!(!parse("").unwrap().measure);
        let args = parse("--measure empty --without dof --without aa").unwrap();
        assert!(args.measure && args.effects.shadows && !args.effects.dof && !args.effects.aa);
        for bad in [
            "--measure nada",
            "--scene",
            "--without dof",
            "--x y",
            "--measure empty --without x",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }
}
