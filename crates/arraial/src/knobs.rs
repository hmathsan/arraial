//! Ajustes em arquivo RON, recarregados com o jogo aberto.

use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use bevy::prelude::*;
use serde::de::DeserializeOwned;

/// Raiz do repositório: o diretório atual se tiver o arquivo, senão a raiz do workspace.
pub fn resolve(path: impl AsRef<Path>) -> PathBuf {
    let path = path.as_ref();
    if path.exists() {
        path.to_owned()
    } else {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path)
    }
}

/// Insere o recurso `T` lido de `path` e o substitui quando o arquivo muda.
/// Adicionar depois de `DefaultPlugins`, para os avisos da carga inicial aparecerem no log.
pub struct KnobsPlugin<T> {
    path: &'static str,
    validate: fn(&T) -> Result<(), String>,
    _knobs: PhantomData<fn() -> T>,
}

impl<T> KnobsPlugin<T> {
    pub fn new(path: &'static str) -> Self {
        Self {
            path,
            validate: |_| Ok(()),
            _knobs: PhantomData,
        }
    }

    /// Recusa valores sem sentido (NaN, min > max, ...).
    pub fn validated(mut self, validate: fn(&T) -> Result<(), String>) -> Self {
        self.validate = validate;
        self
    }
}

pub fn parse<T: DeserializeOwned>(
    text: &str,
    validate: fn(&T) -> Result<(), String>,
) -> Result<T, String> {
    let value = ron::from_str(text).map_err(|e| e.to_string())?;
    validate(&value)?;
    Ok(value)
}

type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn load<T: DeserializeOwned>(path: &Path, validate: fn(&T) -> Result<(), String>) -> Option<T> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|text| parse(&text, validate))
        .map_err(|e| warn!("knobs: {} ignorado: {e}", path.display()))
        .ok()
}

impl<T: Resource + DeserializeOwned + Default> Plugin for KnobsPlugin<T> {
    fn build(&self, app: &mut App) {
        let path = resolve(self.path);
        let validate = self.validate;
        let mut last = stamp(&path);
        app.insert_resource(load(&path, validate).unwrap_or_default());

        let mut since_poll = Duration::ZERO;
        app.add_systems(
            PreUpdate,
            move |mut commands: Commands, time: Res<Time<Real>>| {
                since_poll += time.delta();
                if since_poll < Duration::from_millis(250) {
                    return;
                }
                since_poll = Duration::ZERO;
                let now = stamp(&path);
                if now == last {
                    return;
                }
                last = now;
                if let Some(value) = load(&path, validate) {
                    info!("knobs: {} recarregado", path.display());
                    commands.insert_resource::<T>(value);
                }
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Resource, serde::Deserialize, Default, Debug, PartialEq)]
    #[serde(default, deny_unknown_fields)]
    struct K {
        a: f32,
    }

    fn positive(k: &K) -> Result<(), String> {
        (k.a >= 0.0).then_some(()).ok_or_else(|| "a < 0".into())
    }

    #[test]
    fn parse_rejects_bad_input() {
        assert_eq!(parse::<K>("(a: 2.0)", positive), Ok(K { a: 2.0 }));
        for bad in ["(a: -1.0)", "(a: NaN)", "(b: 1.0)", "(a: ", ""] {
            assert!(parse::<K>(bad, positive).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn bad_file_keeps_last_good_value_and_recovers() {
        let path = std::env::temp_dir().join(format!("arraial-knobs-{}.ron", std::process::id()));
        std::fs::write(&path, "(a: 1.0)").unwrap();
        let name: &'static str = path.to_str().unwrap().to_owned().leak();

        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .add_plugins(KnobsPlugin::<K>::new(name).validated(positive));
        let mut poll = |text: Option<&str>| {
            match text {
                Some(text) => std::fs::write(&path, text).unwrap(),
                None => std::fs::remove_file(&path).unwrap(),
            }
            app.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_secs(1));
            app.update();
            app.world().resource::<K>().a
        };
        // Tamanhos diferentes a cada escrita: não depende da resolução do mtime.
        assert_eq!(poll(Some("(a: -1.00)")), 1.0);
        assert_eq!(poll(None), 1.0);
        assert_eq!(poll(Some("(a: 3.000)")), 3.0);
        std::fs::remove_file(&path).unwrap();
    }
}
