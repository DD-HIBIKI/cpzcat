// skin.rs — Shared KuroCat coat skins (6 built-in breeds from upstream KuroCat
// src/furShader3d.ts & src/catEngine.ts, MIT © qianyiai & contributors).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatSkin {
    Black = 0,
    OrangeTabby = 1,
    Calico = 2,
    Tuxedo = 3,
    Ragdoll = 4,
    Siamese = 5,
}

pub const ALL_SKINS: [CatSkin; 6] = [
    CatSkin::Black,
    CatSkin::OrangeTabby,
    CatSkin::Calico,
    CatSkin::Tuxedo,
    CatSkin::Ragdoll,
    CatSkin::Siamese,
];

impl CatSkin {
    pub fn next(self) -> Self {
        ALL_SKINS[(self as usize + 1) % ALL_SKINS.len()]
    }

    pub fn prev(self) -> Self {
        ALL_SKINS[(self as usize + ALL_SKINS.len() - 1) % ALL_SKINS.len()]
    }

    pub fn id(self) -> &'static str {
        match self {
            CatSkin::Black => "black",
            CatSkin::OrangeTabby => "orange-tabby",
            CatSkin::Calico => "calico",
            CatSkin::Tuxedo => "tuxedo",
            CatSkin::Ragdoll => "ragdoll",
            CatSkin::Siamese => "siamese",
        }
    }

    pub fn hud_name(self) -> &'static str {
        match self {
            CatSkin::Black => "KURO",
            CatSkin::OrangeTabby => "TABBY",
            CatSkin::Calico => "CALICO",
            CatSkin::Tuxedo => "TUXEDO",
            CatSkin::Ragdoll => "RAGDOLL",
            CatSkin::Siamese => "SIAMESE",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "black" | "kuro" | "0" => Some(CatSkin::Black),
            "orange-tabby" | "tabby" | "orange" | "1" => Some(CatSkin::OrangeTabby),
            "calico" | "2" => Some(CatSkin::Calico),
            "tuxedo" | "cow" | "3" => Some(CatSkin::Tuxedo),
            "ragdoll" | "4" => Some(CatSkin::Ragdoll),
            "siamese" | "5" => Some(CatSkin::Siamese),
            _ => None,
        }
    }

    pub fn palette3d(self) -> FurPalette3D {
        match self {
            CatSkin::Black => FurPalette3D {
                fur: 0x0d0d0f,
                light: 0x0d0d0f,
                dark: 0x0d0d0f,
                patch_a: 0x0d0d0f,
                patch_b: 0x0d0d0f,
                point: 0x0d0d0f,
                inner: 0x1a1b22,
                paw: 0x0e0e11,
                whisker: 0xd4d8e0,
                whisker_alpha: 0.56,
                nose: None,
                mouth: None,
                eye_top: 0xd7f346,
                eye_bottom: 0xbde62c,
                pupil: 0x0c0d0f,
                lid: 0xd4f044,
                squint_line: 0xd4f044,
                eye_catchlight: false,
                is_dark_fur: true,
                stripes: 0.0,
                muzzle: 0.0,
                bib: 0.0,
                calico: 0.0,
                tuxedo: 0.0,
                points: 0.0,
                inner_amt: 0.42,
                shade: 1.0,
                tail_fluffy: false,
                accent: 0xd4f044,
            },
            CatSkin::OrangeTabby => FurPalette3D {
                fur: 0xef9e4b,
                light: 0xfff4e0,
                dark: 0xb75816,
                patch_a: 0xef9e4b,
                patch_b: 0xef9e4b,
                point: 0xef9e4b,
                inner: 0xf4b8ae,
                paw: 0xfff5e4,
                whisker: 0xfff9ee,
                whisker_alpha: 0.68,
                nose: Some(0xee8d98),
                mouth: Some(0x86502d),
                eye_top: 0xb96c14,
                eye_bottom: 0xffd66b,
                pupil: 0x15120e,
                lid: 0x6b3b15,
                squint_line: 0x6b3b15,
                eye_catchlight: true,
                is_dark_fur: false,
                stripes: 1.0,
                muzzle: 1.0,
                bib: 1.0,
                calico: 0.0,
                tuxedo: 0.0,
                points: 0.0,
                inner_amt: 0.95,
                shade: 0.88,
                tail_fluffy: false,
                accent: 0xd4f044,
            },
            CatSkin::Calico => FurPalette3D {
                fur: 0xfcfaf4,
                light: 0xfcfaf4,
                dark: 0x35302d,
                patch_a: 0xea9445,
                patch_b: 0x262324,
                point: 0xfcfaf4,
                inner: 0xf2bcc1,
                paw: 0xfcfaf4,
                whisker: 0x85786f,
                whisker_alpha: 0.56,
                nose: Some(0xef95a2),
                mouth: Some(0x6b5e57),
                eye_top: 0x568d3a,
                eye_bottom: 0xcbe87a,
                pupil: 0x101412,
                lid: 0x403632,
                squint_line: 0x403632,
                eye_catchlight: true,
                is_dark_fur: false,
                stripes: 0.0,
                muzzle: 0.0,
                bib: 1.0,
                calico: 1.0,
                tuxedo: 0.0,
                points: 0.0,
                inner_amt: 0.95,
                shade: 0.82,
                tail_fluffy: false,
                accent: 0xd4f044,
            },
            CatSkin::Tuxedo => FurPalette3D {
                fur: 0x191a1f,
                light: 0xfaf9f5,
                dark: 0x191a1f,
                patch_a: 0x191a1f,
                patch_b: 0x191a1f,
                point: 0x191a1f,
                inner: 0xdfb1b8,
                paw: 0xfaf9f5,
                whisker: 0xe6e9f0,
                whisker_alpha: 0.64,
                nose: Some(0xee9aa6),
                mouth: Some(0x6b6f7a),
                eye_top: 0x6ab83d,
                eye_bottom: 0xdaf66a,
                pupil: 0x0d1014,
                lid: 0xc8f052,
                squint_line: 0xc8f052,
                eye_catchlight: true,
                is_dark_fur: true,
                stripes: 0.0,
                muzzle: 1.0,
                bib: 1.0,
                calico: 0.0,
                tuxedo: 1.0,
                points: 0.0,
                inner_amt: 0.82,
                shade: 0.96,
                tail_fluffy: false,
                accent: 0xd4f044,
            },
            CatSkin::Ragdoll => FurPalette3D {
                fur: 0xf7f3ea,
                light: 0xfdfbf7,
                dark: 0x7e6c5e,
                patch_a: 0xf7f3ea,
                patch_b: 0xf7f3ea,
                point: 0x8a786a,
                inner: 0xdec4be,
                paw: 0xfdfbf7,
                whisker: 0x7e6f64,
                whisker_alpha: 0.56,
                nose: Some(0xee8e9e),
                mouth: Some(0x5c524c),
                eye_top: 0x2c5594,
                eye_bottom: 0xa3d2f2,
                pupil: 0x101624,
                lid: 0x222736,
                squint_line: 0x222736,
                eye_catchlight: true,
                is_dark_fur: false,
                stripes: 0.0,
                muzzle: 1.0,
                bib: 1.0,
                calico: 0.0,
                tuxedo: 1.0,
                points: 1.0,
                inner_amt: 0.92,
                shade: 0.85,
                tail_fluffy: true,
                accent: 0x7ac7ff,
            },
            CatSkin::Siamese => FurPalette3D {
                fur: 0xefe3cf,
                light: 0xf7efe0,
                dark: 0x3b2c23,
                patch_a: 0xefe3cf,
                patch_b: 0xefe3cf,
                point: 0x3d2c22,
                inner: 0x7f675b,
                paw: 0x3d2c22,
                whisker: 0x6c5a4f,
                whisker_alpha: 0.56,
                nose: Some(0x2d201a),
                mouth: Some(0x5b453a),
                eye_top: 0x2462be,
                eye_bottom: 0x8ed6ff,
                pupil: 0x0c1220,
                lid: 0x2c2019,
                squint_line: 0x2c2019,
                eye_catchlight: true,
                is_dark_fur: false,
                stripes: 0.0,
                muzzle: 0.0,
                bib: 0.0,
                calico: 0.0,
                tuxedo: 0.0,
                points: 1.0,
                inner_amt: 0.62,
                shade: 0.86,
                tail_fluffy: false,
                accent: 0x7ac7ff,
            },
        }
    }
}

#[derive(Clone, Copy)]
pub struct FurPalette3D {
    pub fur: u32,
    pub light: u32,
    pub dark: u32,
    pub patch_a: u32,
    pub patch_b: u32,
    pub point: u32,
    pub inner: u32,
    pub paw: u32,
    pub whisker: u32,
    pub whisker_alpha: f32,
    pub nose: Option<u32>,
    pub mouth: Option<u32>,
    pub eye_top: u32,
    pub eye_bottom: u32,
    pub pupil: u32,
    pub lid: u32,
    pub squint_line: u32,
    pub eye_catchlight: bool,
    pub is_dark_fur: bool,
    pub stripes: f32,
    pub muzzle: f32,
    pub bib: f32,
    pub calico: f32,
    pub tuxedo: f32,
    pub points: f32,
    pub inner_amt: f32,
    pub shade: f32,
    pub tail_fluffy: bool,
    pub accent: u32,
}

/// Convert sRGB 0xRRGGBB hex into linear-space RGB floats (matches Three.js SRGBColorSpace).
#[inline]
pub fn hex_to_linear(hex: u32) -> [f32; 3] {
    fn s2l(c: f32) -> f32 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    [
        s2l(((hex >> 16) & 0xff) as f32 / 255.0),
        s2l(((hex >> 8) & 0xff) as f32 / 255.0),
        s2l((hex & 0xff) as f32 / 255.0),
    ]
}
