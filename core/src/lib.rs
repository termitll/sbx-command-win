//! Core domain model, Creative AE-7 hardware/COM identifiers, backend trait,
//! deterministic mock backend, and (on Windows) Core Audio + `CtxHdC64.dll` adapters.

pub mod backend;
pub mod keys;
pub mod mock;
pub mod model;

#[cfg(windows)]
pub mod win;

pub use backend::{Ae7Backend, BackendError, BackendKind, BackendResult, ProbeReport};
pub use mock::MockBackend;
pub use model::{
    Ae7State, AudioQuality, CardModel, DacFilter, DeviceCapabilities, DeviceInfo, DirectModeState,
    EqState, HeadphoneGain, MixFormat, OutputMode, SbxSettings, EQ_BAND_FREQS_HZ, EQ_BAND_LABELS,
};
