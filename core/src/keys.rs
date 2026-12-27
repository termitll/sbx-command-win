//! Verified Creative Sound Blaster AE-7 identifiers, COM GUIDs, and `FxProperties` keys
//! gathered from `oem92.inf` (`6.0.105.65`) and `CtxHdC64.dll` (`CtHdaCtlLib`).

/// Simple 128-bit GUID representation usable on both Windows and non-Windows hosts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GuidBytes {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

impl GuidBytes {
    pub const fn new(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Self {
        Self {
            data1,
            data2,
            data3,
            data4,
        }
    }
}

/// Property key (`FMTID`, `PID`) matching Windows `PROPERTYKEY`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PropKey {
    pub fmtid: GuidBytes,
    pub pid: u32,
}

impl PropKey {
    pub const fn new(fmtid: GuidBytes, pid: u32) -> Self {
        Self { fmtid, pid }
    }
}

/// Creative PCI controller & HDA codec hardware identifiers from `oem92.inf` (`6.0.105.65`).
pub mod hw_ids {
    pub const PCI_VENDOR_ID: u16 = 0x1102;
    pub const PCI_DEVICE_IDS: [u16; 2] = [0x0010, 0x0012];
    pub const HDA_DEVICE_IDS: [u16; 3] = [0x0011, 0x0013, 0x0015];
    pub const SUBSYS_AE5: u16 = 0x0051;
    pub const SUBSYS_AE3: u16 = 0x0061;
    pub const SUBSYS_AE9: u16 = 0x0071;
    pub const SUBSYS_AE9_PE: u16 = 0x0073;
    pub const SUBSYS_AE7: u16 = 0x0081;
    pub const SUBSYS_AE5_PLUS: u16 = 0x0191;
    pub const PCI_SUBSYS_STR: &str = "SUBSYS_00811102";
    pub const HDA_SUBSYS_STR: &str = "SUBSYS_11020081";
    pub const FRIENDLY_NAME_MARKER: &str = "Sound Blaster AE-7";
    pub const GENERIC_SB_MARKER: &str = "Sound Blaster";
    pub const EXPECTED_DRIVER_INF: &str = "oem92.inf";
    pub const EXPECTED_DRIVER_VERSION: &str = "6.0.105.65";

    /// Hardware descriptor for a `SoundCore3D.NTAMD64` card declared in `oem92.inf`.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct AeModelSpec {
        pub subsys_id: u16,
        pub friendly_name: &'static str,
        pub product_dir: &'static str,
        pub verified: bool,
    }

    pub const AE_SERIES_MODELS: &[AeModelSpec] = &[
        AeModelSpec {
            subsys_id: SUBSYS_AE7,
            friendly_name: "Sound Blaster AE-7",
            product_dir: "AE7",
            verified: true,
        },
        AeModelSpec {
            subsys_id: SUBSYS_AE5_PLUS,
            friendly_name: "Sound BlasterX AE-5 Plus",
            product_dir: "AE5Plus",
            verified: false,
        },
        AeModelSpec {
            subsys_id: SUBSYS_AE5,
            friendly_name: "Sound BlasterX AE-5",
            product_dir: "AE5",
            verified: false,
        },
        AeModelSpec {
            subsys_id: SUBSYS_AE3,
            friendly_name: "Sound BlasterX AE-3",
            product_dir: "AE3",
            verified: false,
        },
        AeModelSpec {
            subsys_id: SUBSYS_AE9_PE,
            friendly_name: "Sound Blaster AE-9PE",
            product_dir: "AE9PE",
            verified: false,
        },
        AeModelSpec {
            subsys_id: SUBSYS_AE9,
            friendly_name: "Sound Blaster AE-9",
            product_dir: "AE9",
            verified: false,
        },
    ];
}

/// Creative COM class & interface GUIDs embedded in `CtxHdC64.dll` (`CtHdaCtlLib`).
pub mod com {
    use super::GuidBytes;

    /// CoClass `CtHdaMgr` (`{3C0E7BA7-F9C3-460F-BCBE-FC91A06EF3F3}`).
    /// Note: registered only in 32-bit `WOW6432Node` by `oem92.inf`; loaded directly from
    /// `C:\WINDOWS\System32\CtxHdC64.dll` via `DllGetClassObject` in 64-bit processes.
    pub const CLSID_CT_HDA_MGR: GuidBytes = GuidBytes::new(
        0x3c0e_7ba7,
        0xf9c3,
        0x460f,
        [0xbc, 0xbe, 0xfc, 0x91, 0xa0, 0x6e, 0xf3, 0xf3],
    );

    /// `ISoundCore` (`{6111E7C4-3EA4-47ED-B074-C638875282C4}`).
    pub const IID_ISOUND_CORE: GuidBytes = GuidBytes::new(
        0x6111_e7c4,
        0x3ea4,
        0x47ed,
        [0xb0, 0x74, 0xc6, 0x38, 0x87, 0x52, 0x82, 0xc4],
    );

    /// `IEventNotify` (`{F6CB394A-A680-45C0-ACD2-F0595626A3FD}`).
    pub const IID_IEVENT_NOTIFY: GuidBytes = GuidBytes::new(
        0xf6cb_394a,
        0xa680,
        0x45c0,
        [0xac, 0xd2, 0xf0, 0x59, 0x56, 0x26, 0xa3, 0xfd],
    );

    /// `ICallback` (`{B353C442-C49D-4532-9E3A-1B20A182FD00}`).
    pub const IID_ICALLBACK: GuidBytes = GuidBytes::new(
        0xb353_c442,
        0xc49d,
        0x4532,
        [0x9e, 0x3a, 0x1b, 0x20, 0xa1, 0x82, 0xfd, 0x00],
    );

    /// `CT_GUID` (`{AC6D33B1-0629-4D06-A0D6-73D896269347}`).
    pub const CT_GUID: GuidBytes = GuidBytes::new(
        0xac6d_33b1,
        0x0629,
        0x4d06,
        [0xa0, 0xd6, 0x73, 0xd8, 0x96, 0x26, 0x93, 0x47],
    );

    /// Primary 64-bit control library path (never copied into repo).
    pub const CTX_HDC64_SYSTEM_PATH: &str = r"C:\WINDOWS\System32\CtxHdC64.dll";
    /// Fallback DriverStore path observed on the reference Win11 AE-7 package (`6.0.105.65`).
    pub const CTX_HDC64_DRIVERSTORE_GLOB_HINT: &str = "ctxhda.inf_amd64_";
}

/// Verified `FxProperties` and endpoint property keys (used for readback/diagnostics and verification).
pub mod fx_keys {
    use super::{GuidBytes, PropKey};

    /// `{77f01702-a9d1-11df-a289-000bdb7312a5}` — Malcolm device control mirror.
    pub const FMTID_MALCOLM: GuidBytes = GuidBytes::new(
        0x77f0_1702,
        0xa9d1,
        0x11df,
        [0xa2, 0x89, 0x00, 0x0b, 0xdb, 0x73, 0x12, 0xa5],
    );

    /// `{77f01703-a9d1-11df-a289-000bdb7312a5}` — Direct / speaker mode state.
    pub const FMTID_MODE: GuidBytes = GuidBytes::new(
        0x77f0_1703,
        0xa9d1,
        0x11df,
        [0xa2, 0x89, 0x00, 0x0b, 0xdb, 0x73, 0x12, 0xa5],
    );

    /// `{77f01723-a9d1-11df-a289-000bdb7312a5}` — Mirrored mode state (`0x80000000` DSP / `0x90000000` Direct).
    pub const FMTID_MODE_ALT: GuidBytes = GuidBytes::new(
        0x77f0_1723,
        0xa9d1,
        0x11df,
        [0xa2, 0x89, 0x00, 0x0b, 0xdb, 0x73, 0x12, 0xa5],
    );

    /// `{77f01601-a9d1-11df-a289-000bdb7312a5}` — Feature dirty/last-changed PID tracker (`VT_UI8`).
    pub const FMTID_LAST_CHANGED: GuidBytes = GuidBytes::new(
        0x77f0_1601,
        0xa9d1,
        0x11df,
        [0xa2, 0x89, 0x00, 0x0b, 0xdb, 0x73, 0x12, 0xa5],
    );

    /// `Headphone Gain (Xamp)`: `0 = Low`, `1 = Normal`, `2 = High` (`REG_DWORD`).
    pub const HEADPHONE_GAIN: PropKey = PropKey::new(FMTID_MALCOLM, 16);
    /// `ESS SABRE DAC Filter`: `0 = Fast Roll Off`, `1 = Slow Roll Off`, `2 = Minimum Phase` (`REG_DWORD`).
    pub const DAC_FILTER: PropKey = PropKey::new(FMTID_MALCOLM, 21);
    /// `MultiplexOutput` (`Speakers` vs `Headphones`) mirror.
    pub const MULTIPLEX_OUTPUT: PropKey = PropKey::new(FMTID_MALCOLM, 15);
    /// `DirectMode` (`0x80000000` = DSP OFF, `0x90000000` = Direct ON).
    pub const DIRECT_MODE_FLAG: PropKey = PropKey::new(FMTID_MODE, 0);
    /// Alternate mirrored `DirectMode` flag.
    pub const DIRECT_MODE_FLAG_ALT: PropKey = PropKey::new(FMTID_MODE_ALT, 0);
    /// Last changed Malcolm PID (`eFeature_System_MalcolmDeviceControl = 0x01000001`).
    pub const LAST_CHANGED_MALCOLM: PropKey = PropKey::new(FMTID_LAST_CHANGED, 0x0100_0001);

    /// `CTPKEY_SOUNDCOREXCTL_CLSID` (`{d8570091-af3f-4615-9faa-a24845d10936},0`).
    pub const CTPKEY_SOUNDCOREXCTL_CLSID: PropKey = PropKey::new(
        GuidBytes::new(
            0xd857_0091,
            0xaf3f,
            0x4615,
            [0x9f, 0xaa, 0xa2, 0x48, 0x45, 0xd1, 0x09, 0x36],
        ),
        0,
    );

    /// `PKEY_CTGUID` (`{f5376650-918f-4cf4-91fb-d123cf4e1350},1`).
    pub const PKEY_CTGUID: PropKey = PropKey::new(
        GuidBytes::new(
            0xf537_6650,
            0x918f,
            0x4cf4,
            [0x91, 0xfb, 0xd1, 0x23, 0xcf, 0x4e, 0x13, 0x50],
        ),
        1,
    );
}
