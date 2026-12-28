// SPDX-License-Identifier: MIT OR Apache-2.0

//! Discovers user profiles + Creative AE-7 JSON presets (read-only) with clean built-in fallbacks.

use std::collections::HashSet;

use sbx_win_core::SbxSettings;
use sbx_win_profiles::{
    CreativeEqPreset, CreativeEqSetting, CreativeProfile, EqBandJson, creative_product_eq_dirs,
    creative_product_profile_dirs, load_eq_presets_from_dir, load_profiles_from_dir,
    user_eq_presets_dir, user_profiles_dir,
};

pub fn load_available_profiles(product_hints: &[&str]) -> Vec<CreativeProfile> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // User-saved profiles take priority over Creative defaults with the same ID.
    let mut dirs = vec![user_profiles_dir()];
    dirs.extend(creative_product_profile_dirs(product_hints));

    for dir in dirs {
        for p in load_profiles_from_dir(&dir) {
            if seen.insert(p.id.to_ascii_lowercase()) {
                out.push(p);
            }
        }
    }

    if out.is_empty() {
        out.push(CreativeProfile::from_sbx(
            "Gaming",
            "Gaming",
            &SbxSettings {
                master_enabled: true,
                surround_enabled: false,
                surround_level: 0.67,
                crystalizer_enabled: true,
                crystalizer_level: 0.30,
                bass_enabled: false,
                bass_level: 0.10,
                bass_xover_hz: 80.0,
                svm_enabled: false,
                svm_level: 0.74,
                svm_mode: 0,
                dialog_plus_enabled: false,
                dialog_plus_level: 0.50,
                scout_enabled: false,
            },
        ));
        out.push(CreativeProfile::from_sbx(
            "Cinema",
            "Cinema",
            &SbxSettings {
                master_enabled: true,
                surround_enabled: true,
                surround_level: 0.75,
                crystalizer_enabled: true,
                crystalizer_level: 0.55,
                bass_enabled: true,
                bass_level: 0.40,
                bass_xover_hz: 80.0,
                svm_enabled: false,
                svm_level: 0.50,
                svm_mode: 0,
                dialog_plus_enabled: true,
                dialog_plus_level: 0.60,
                scout_enabled: false,
            },
        ));
        out.push(CreativeProfile::from_sbx(
            "Concert",
            "Concert",
            &SbxSettings {
                master_enabled: true,
                surround_enabled: true,
                surround_level: 0.45,
                crystalizer_enabled: true,
                crystalizer_level: 0.40,
                bass_enabled: true,
                bass_level: 0.25,
                bass_xover_hz: 80.0,
                svm_enabled: false,
                svm_level: 0.50,
                svm_mode: 0,
                dialog_plus_enabled: false,
                dialog_plus_level: 0.30,
                scout_enabled: false,
            },
        ));
    }

    out
}

fn make_eq_preset(id: &str, name: &str, values: [f32; 10]) -> CreativeEqPreset {
    const FREQS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
    let bands: Vec<EqBandJson> = FREQS
        .iter()
        .zip(values.iter())
        .map(|(&frequency, &value)| EqBandJson { frequency, value })
        .collect();
    CreativeEqPreset {
        version: "1.0.0.0".to_string(),
        product: "AE7".to_string(),
        id: id.to_string(),
        name: name.to_string(),
        r#type: 0,
        order: 0,
        settings: vec![
            CreativeEqSetting {
                r#type: "Speaker".to_string(),
                unit: "dB".to_string(),
                pre_amp: 0.0,
                bands: bands.clone(),
            },
            CreativeEqSetting {
                r#type: "Headphone".to_string(),
                unit: "dB".to_string(),
                pre_amp: 0.0,
                bands,
            },
        ],
    }
}

pub fn load_available_eq_presets(product_hints: &[&str]) -> Vec<CreativeEqPreset> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // User-saved EQ presets take priority over Creative defaults with the same ID.
    let mut dirs = vec![user_eq_presets_dir()];
    dirs.extend(creative_product_eq_dirs(product_hints));

    for dir in dirs {
        for p in load_eq_presets_from_dir(&dir) {
            if seen.insert(p.id.to_ascii_lowercase()) {
                out.push(p);
            }
        }
    }

    if out.is_empty() {
        out.push(make_eq_preset("Flat", "Flat", [0.0; 10]));
        out.push(make_eq_preset("Gaming", "Gaming", [1.0, 1.0, 2.0, -1.0, 0.0, 2.0, 1.0, 1.0, 2.0, 1.0]));
        out.push(make_eq_preset("Rock", "Rock", [5.0, 4.0, 2.0, -1.0, -1.0, 1.0, 3.0, 4.0, 5.0, 5.0]));
        out.push(make_eq_preset("Pop", "Pop", [-1.0, 1.0, 3.0, 4.0, 3.0, 0.0, -1.0, -1.0, 1.0, 2.0]));
        out.push(make_eq_preset("Jazz", "Jazz", [3.0, 2.0, 1.0, 2.0, -1.0, -1.0, 0.0, 1.0, 2.0, 3.0]));
        out.push(make_eq_preset("Vocal", "Vocal", [-2.0, -2.0, -1.0, 1.0, 4.0, 5.0, 4.0, 2.0, 0.0, -1.0]));
    }

    out
}
