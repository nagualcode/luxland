//! The factory presets, built in. Files in `factory/` and the list of them
//! come from `tools/gen_presets.py`. A file says only what differs from the
//! plug-in as it opens.

use crate::params::{KEYS, LuxlandParams};
use truce::prelude::*;

pub struct Preset {
    pub uuid: String,
    pub name: String,
    pub category: String,
    pub comment: String,
    /// Plain values, in the order of [`KEYS`].
    pub values: Vec<f64>,
}

include!("preset_files.rs");

fn parse(text: &str, open: &[f64]) -> Preset {
    let mut p = Preset { uuid: String::new(), name: String::new(), category: String::new(), comment: String::new(), values: open.to_vec() };
    let mut inside = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[params]";
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if inside {
            if let (Some(i), Ok(x)) = (KEYS.iter().position(|(n, _)| *n == k), v.parse()) {
                p.values[i] = x;
            }
        } else {
            let s = v.trim_matches('"').to_string();
            match k {
                "uuid" => p.uuid = s,
                "name" => p.name = s,
                "category" => p.category = s,
                "comment" => p.comment = s,
                _ => {}
            }
        }
    }
    p
}

pub fn library() -> &'static [Preset] {
    static LIB: std::sync::OnceLock<Vec<Preset>> = std::sync::OnceLock::new();
    LIB.get_or_init(|| {
        let infos = LuxlandParams::new().param_infos();
        let open: Vec<f64> = KEYS
            .iter()
            .map(|(_, id)| {
                let id: u32 = (*id).into();
                infos.iter().find(|i| i.id == id).map_or(0.0, |i| i.default_plain)
            })
            .collect();
        FILES.iter().map(|t| parse(t, &open)).collect()
    })
}
