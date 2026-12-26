//! AE-7 compatible JSON profile and EQ preset storage.

pub mod schema;
pub mod store;

pub use schema::{
    CreativeEqPreset, CreativeEqSetting, CreativeProfile, CreativeProfileSetting, EqBandJson,
    ToggleLevel,
};
pub use store::{
    creative_ae7_eq_dirs, creative_ae7_profile_dirs, load_eq_presets_from_dir, load_profile,
    load_profiles_from_dir, save_profile, user_profiles_dir,
};
