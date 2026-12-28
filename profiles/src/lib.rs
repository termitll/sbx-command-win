// SPDX-License-Identifier: MIT OR Apache-2.0

//! AE-7 compatible JSON profile and EQ preset storage.

pub mod schema;
pub mod store;

pub use schema::{
    CreativeEqPreset, CreativeEqSetting, CreativeProfile, CreativeProfileSetting, EqBandJson,
    ToggleLevel,
};
pub use store::{
    MAX_FILES_PER_DIR, MAX_JSON_BYTES, atomic_write, creative_ae7_eq_dirs,
    creative_ae7_profile_dirs, creative_product_eq_dirs, creative_product_profile_dirs,
    delete_user_json, is_safe_stem, load_eq_preset, load_eq_presets_from_dir, load_profile,
    load_profiles_from_dir, read_json_bounded, save_eq_preset, save_profile, user_eq_presets_dir,
    user_profiles_dir,
};
