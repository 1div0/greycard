//! The color science the film model's ends use: RGB spaces, the von
//! Kries adaptations CAT16 and CAT02, the sRGB encoding, OkLab,
//! CAM16-UCS, and CIEDE2000 for measuring how far two renders differ.
//!
//! Upstream (spektrafilm, https://github.com/andreavolpato/spektrafilm,
//! copyright 2026 Andrea Volpato, GPL-3.0-or-later) calls the
//! colour-science library for all of this; we wrote each from its
//! published definition, in colour-science's conventions where they
//! decide a number: its sRGB matrices are IEC 61966-2-1's rounded
//! pair, other spaces' matrices come from their primaries and white,
//! an adaptation maps one white's XYZ at Y = 1 onto the other's, and
//! CAM16-UCS scales XYZ at Y = 1 by 100 before the appearance model.
//! CAM16 is Li et al., "Comprehensive color solutions: CAM16, CAT16,
//! and CAM16-UCS", Color Res. Appl. 42 (2017); OkLab is Ottosson's
//! (2020); CIEDE2000 is Sharma, Wu, and Dalal, Color Res. Appl. 30
//! (2005).

/// A 3 by 3 matrix, rows first.
pub type M3 = [[f64; 3]; 3];

pub fn mul(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

pub fn mulv(m: &M3, v: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| m[i][0] * v[0] + m[i][1] * v[1] + m[i][2] * v[2])
}

/// The inverse, by cofactors. A singular matrix gives infinities.
pub fn inv(m: &M3) -> M3 {
    let c = |i: usize, j: usize| {
        let (r0, r1) = ((i + 1) % 3, (i + 2) % 3);
        let (c0, c1) = ((j + 1) % 3, (j + 2) % 3);
        m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0]
    };
    let det = m[0][0] * c(0, 0) + m[0][1] * c(0, 1) + m[0][2] * c(0, 2);
    std::array::from_fn(|i| std::array::from_fn(|j| c(j, i) / det))
}

pub fn diag(d: [f64; 3]) -> M3 {
    [[d[0], 0.0, 0.0], [0.0, d[1], 0.0], [0.0, 0.0, d[2]]]
}

/// A chromaticity's XYZ at Y = 1.
pub fn xy_to_xyz(xy: [f64; 2]) -> [f64; 3] {
    [xy[0] / xy[1], 1.0, (1.0 - xy[0] - xy[1]) / xy[1]]
}

/// An XYZ's chromaticity.
pub fn xyz_to_xy(xyz: [f64; 3]) -> [f64; 2] {
    let s = xyz[0] + xyz[1] + xyz[2];
    [xyz[0] / s, xyz[1] / s]
}

/// The RGB to XYZ matrix of three primaries and a white, the white at
/// Y = 1.
pub fn primaries_matrix(primaries: [[f64; 2]; 3], white: [f64; 2]) -> M3 {
    let p: M3 = std::array::from_fn(|row| {
        std::array::from_fn(|col| {
            let [x, y] = primaries[col];
            [x, y, 1.0 - x - y][row]
        })
    });
    let w = mulv(&inv(&p), xy_to_xyz(white));
    mul(&p, &diag(w))
}

/// The CIE's D65 white, as the RGB spaces state it.
pub const D65_XY: [f64; 2] = [0.3127, 0.3290];
/// The CIE's D50 white, as ProPhoto RGB states it.
pub const D50_XY: [f64; 2] = [0.3457, 0.3585];

/// The RGB spaces the model's ends speak.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RgbSpace {
    /// ITU-R BT.2020, linear: greycard's working space.
    Rec2020,
    /// ROMM RGB, linear: upstream's default input.
    ProPhoto,
    /// sRGB primaries, linear (the encoding is [`srgb_encode`]):
    /// upstream's default output.
    Srgb,
}

/// sRGB's RGB to XYZ matrix as IEC 61966-2-1 rounds it, the one
/// colour-science uses.
const SRGB_TO_XYZ: M3 = [
    [0.4124, 0.3576, 0.1805],
    [0.2126, 0.7152, 0.0722],
    [0.0193, 0.1192, 0.9505],
];
/// Its XYZ to RGB matrix, rounded on its own: not the exact inverse.
const XYZ_TO_SRGB: M3 = [
    [3.2406, -1.5372, -0.4986],
    [-0.9689, 1.8758, 0.0415],
    [0.0557, -0.2040, 1.0570],
];
/// ROMM RGB's matrices as ISO 22028-2 rounds them, the ones
/// colour-science uses for ProPhoto RGB. Their rows do not quite sum
/// to D50: a grey is a hair off white, which moves a film's exposure
/// by up to 3 parts in 10,000.
const PROPHOTO_TO_XYZ: M3 = [
    [0.7977, 0.1352, 0.0313],
    [0.2880, 0.7119, 0.0001],
    [0.0000, 0.0000, 0.8249],
];
const XYZ_TO_PROPHOTO: M3 = [
    [1.3460, -0.2556, -0.0511],
    [-0.5446, 1.5082, 0.0205],
    [0.0000, 0.0000, 1.2123],
];

impl RgbSpace {
    pub fn white(self) -> [f64; 2] {
        match self {
            Self::Rec2020 | Self::Srgb => D65_XY,
            Self::ProPhoto => D50_XY,
        }
    }

    pub fn to_xyz(self) -> M3 {
        match self {
            Self::Rec2020 => {
                primaries_matrix([[0.708, 0.292], [0.170, 0.797], [0.131, 0.046]], D65_XY)
            }
            Self::ProPhoto => PROPHOTO_TO_XYZ,
            Self::Srgb => SRGB_TO_XYZ,
        }
    }

    pub fn from_xyz(self) -> M3 {
        match self {
            Self::Srgb => XYZ_TO_SRGB,
            Self::ProPhoto => XYZ_TO_PROPHOTO,
            Self::Rec2020 => inv(&self.to_xyz()),
        }
    }

    /// The space's own transfer function, linear to encoded, as
    /// colour-science's `cctf_encoding` for it: sRGB's (IEC
    /// 61966-2-1), ROMM's (ISO 22028-2), and BT.2020's OETF with its
    /// 10-bit constants, colour-science's default. Below each curve's
    /// break, negatives included, the line.
    pub fn encode(self, v: f64) -> f64 {
        match self {
            Self::Srgb => srgb_encode(v),
            Self::ProPhoto => {
                if v < ROMM_ET {
                    16.0 * v
                } else {
                    v.powf(1.0 / 1.8)
                }
            }
            Self::Rec2020 => {
                if v < BT2020_BETA {
                    4.5 * v
                } else {
                    BT2020_ALPHA * v.powf(0.45) - (BT2020_ALPHA - 1.0)
                }
            }
        }
    }

    /// A linear RGB encoded as upstream's scan encodes it:
    /// colour-science's `RGB_to_RGB` from the space to itself, which
    /// goes through XYZ on the space's two matrices before the curve.
    /// For sRGB and ProPhoto those are rounded each on its own, so
    /// their product is not quite the identity: sRGB's lifts white by
    /// 1.5e-5, 5.4e-5, and 1.6e-5, which moves an encoded mid grey's
    /// green by 1.2e-5. Rec.2020's inverse is exact.
    pub fn encode_rgb(self, rgb: [f64; 3]) -> [f64; 3] {
        let round_trip = mul(&self.from_xyz(), &self.to_xyz());
        mulv(&round_trip, rgb).map(|v| self.encode(v))
    }

    /// The inverse of [`RgbSpace::encode`].
    pub fn decode(self, v: f64) -> f64 {
        match self {
            Self::Srgb => srgb_decode(v),
            Self::ProPhoto => {
                if v < 16.0 * ROMM_ET {
                    v / 16.0
                } else {
                    v.powf(1.8)
                }
            }
            Self::Rec2020 => {
                if v < 4.5 * BT2020_BETA {
                    v / 4.5
                } else {
                    ((v + BT2020_ALPHA - 1.0) / BT2020_ALPHA).powf(1.0 / 0.45)
                }
            }
        }
    }
}

/// ROMM's break, 16^(1.8 / (1 - 1.8)).
const ROMM_ET: f64 = 1.0 / 512.0;
/// BT.2020's OETF constants for 10-bit systems.
const BT2020_ALPHA: f64 = 1.099;
const BT2020_BETA: f64 = 0.018;

/// CAT16's cone space (Li et al. 2017).
pub const CAT16: M3 = [
    [0.401288, 0.650173, -0.051461],
    [-0.250268, 1.204414, 0.045854],
    [-0.002079, 0.048952, 0.953127],
];

/// CAT02's cone space (CIECAM02).
pub const CAT02: M3 = [
    [0.7328, 0.4296, -0.1624],
    [-0.7036, 1.6975, 0.0061],
    [0.0030, 0.0136, 0.9834],
];

/// The von Kries adaptation in a cone space from one white to another,
/// complete: XYZ under `from` to XYZ under `to`.
pub fn adaptation(cone: &M3, from: [f64; 2], to: [f64; 2]) -> M3 {
    let s = mulv(cone, xy_to_xyz(from));
    let d = mulv(cone, xy_to_xyz(to));
    mul(
        &inv(cone),
        &mul(&diag([d[0] / s[0], d[1] / s[1], d[2] / s[2]]), cone),
    )
}

/// sRGB's transfer function, linear to encoded.
pub fn srgb_encode(v: f64) -> f64 {
    if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// The inverse of [`srgb_encode`].
pub fn srgb_decode(v: f64) -> f64 {
    if v <= 12.92 * 0.0031308 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// A power that keeps the sign: colour-science's `spow`.
fn spow(v: f64, p: f64) -> f64 {
    v.signum() * v.abs().powf(p)
}

const OKLAB_M1: M3 = [
    [0.8189330101, 0.3618667424, -0.1288597137],
    [0.0329845436, 0.9293118715, 0.0361456387],
    [0.0482003018, 0.2643662691, 0.6338517070],
];
const OKLAB_M2: M3 = [
    [0.2104542553, 0.7936177850, -0.0040720468],
    [1.9779984951, -2.4285922050, 0.4505937099],
    [0.0259040371, 0.7827717662, -0.8086757660],
];

pub fn xyz_to_oklab(xyz: [f64; 3]) -> [f64; 3] {
    let lms = mulv(&OKLAB_M1, xyz).map(|v| spow(v, 1.0 / 3.0));
    mulv(&OKLAB_M2, lms)
}

pub fn oklab_to_xyz(lab: [f64; 3]) -> [f64; 3] {
    let lms = mulv(&inv(&OKLAB_M2), lab).map(|v| spow(v, 3.0));
    mulv(&inv(&OKLAB_M1), lms)
}

/// CAM16-UCS under fixed viewing conditions: the average surround, an
/// adapting luminance, a background, and an adopted white. Forward and
/// inverse map XYZ at Y = 1 for the white to J', a', b'.
#[derive(Debug, Clone)]
pub struct Cam16Ucs {
    d_rgb: [f64; 3],
    f_l: f64,
    n: f64,
    n_bb: f64,
    z: f64,
    a_w: f64,
    m16_inv: M3,
}

/// The average surround's F, c, and N_c.
const SURROUND: (f64, f64, f64) = (1.0, 0.69, 1.0);
/// CAM16-UCS's c1 and c2.
const UCS_C1: f64 = 0.007;
const UCS_C2: f64 = 0.0228;

impl Cam16Ucs {
    /// `xyz_w` at Y = 1, `l_a` in cd/m², `y_b` relative to 100.
    pub fn new(xyz_w: [f64; 3], l_a: f64, y_b: f64) -> Self {
        let xyz_w = xyz_w.map(|v| v * 100.0);
        let y_w = xyz_w[1];
        let (f, _, _) = SURROUND;
        let rgb_w = mulv(&CAT16, xyz_w);
        let d = (f * (1.0 - (1.0 / 3.6) * ((-l_a - 42.0) / 92.0).exp())).clamp(0.0, 1.0);
        let n = y_b / y_w;
        let k = 1.0 / (5.0 * l_a + 1.0);
        let k4 = k.powi(4);
        let f_l = 0.2 * k4 * (5.0 * l_a) + 0.1 * (1.0 - k4).powi(2) * (5.0 * l_a).cbrt();
        let n_bb = 0.725 * (1.0 / n).powf(0.2);
        let z = 1.48 + n.sqrt();
        let d_rgb = rgb_w.map(|w| d * y_w / w + 1.0 - d);
        let rgb_aw: [f64; 3] = std::array::from_fn(|i| compress(d_rgb[i] * rgb_w[i], f_l));
        let a_w = achromatic(rgb_aw, n_bb);
        Self {
            d_rgb,
            f_l,
            n,
            n_bb,
            z,
            a_w,
            m16_inv: inv(&CAT16),
        }
    }

    /// J', a', b' of an XYZ.
    pub fn forward(&self, xyz: [f64; 3]) -> [f64; 3] {
        let (_, c, n_c) = SURROUND;
        let rgb = mulv(&CAT16, xyz.map(|v| v * 100.0));
        let rgb_a: [f64; 3] = std::array::from_fn(|i| compress(self.d_rgb[i] * rgb[i], self.f_l));
        let a = rgb_a[0] - 12.0 * rgb_a[1] / 11.0 + rgb_a[2] / 11.0;
        let b = (rgb_a[0] + rgb_a[1] - 2.0 * rgb_a[2]) / 9.0;
        let h = b.atan2(a).to_degrees().rem_euclid(360.0);
        let e_t = 0.25 * ((h.to_radians() + 2.0).cos() + 3.8);
        let big_a = achromatic(rgb_a, self.n_bb);
        let j = 100.0 * spow(big_a / self.a_w, c * self.z);
        let t = (50000.0 / 13.0) * n_c * self.n_bb * (e_t * (a * a + b * b).sqrt())
            / (rgb_a[0] + rgb_a[1] + 21.0 * rgb_a[2] / 20.0);
        let chroma = spow(t, 0.9) * spow(j / 100.0, 0.5) * spow(1.64 - 0.29f64.powf(self.n), 0.73);
        let m = chroma * spow(self.f_l, 0.25);
        let jp = (1.0 + 100.0 * UCS_C1) * j / (1.0 + UCS_C1 * j);
        let mp = (UCS_C2 * m).ln_1p() / UCS_C2;
        let hr = h.to_radians();
        [jp, mp * hr.cos(), mp * hr.sin()]
    }

    /// The XYZ of a J', a', b'.
    pub fn inverse(&self, jab: [f64; 3]) -> [f64; 3] {
        let (_, c, n_c) = SURROUND;
        let [jp, ap, bp] = jab;
        let j = -jp / (UCS_C1 * jp - 1.0 - 100.0 * UCS_C1);
        let mp = ap.hypot(bp);
        let h = bp.atan2(ap).to_degrees().rem_euclid(360.0);
        let m = (mp * UCS_C2).exp_m1() / UCS_C2;
        let chroma = m / spow(self.f_l, 0.25);
        let jj = j.max(f64::EPSILON);
        let t = spow(
            chroma / ((jj / 100.0).sqrt() * spow(1.64 - 0.29f64.powf(self.n), 0.73)),
            1.0 / 0.9,
        );
        let e_t = 0.25 * ((h.to_radians() + 2.0).cos() + 3.8);
        let big_a = self.a_w * spow(j / 100.0, 1.0 / (c * self.z));
        let p2 = big_a / self.n_bb + 0.305;
        let p3 = 21.0 / 20.0;
        let hr = h.to_radians();
        let (sin, cos) = hr.sin_cos();
        let (a, b) = if t == 0.0 {
            (0.0, 0.0)
        } else {
            let p1 = (50000.0 / 13.0) * n_c * self.n_bb * e_t / t;
            let num = p2 * (2.0 + p3) * (460.0 / 1403.0);
            if sin.abs() >= cos.abs() {
                let b = num
                    / (p1 / sin + (2.0 + p3) * (220.0 / 1403.0) * (cos / sin) - 27.0 / 1403.0
                        + p3 * (6300.0 / 1403.0));
                (b * (cos / sin), b)
            } else {
                let a = num
                    / (p1 / cos + (2.0 + p3) * (220.0 / 1403.0)
                        - (27.0 / 1403.0 - p3 * (6300.0 / 1403.0)) * (sin / cos));
                (a, a * (sin / cos))
            }
        };
        let rgb_a = [
            (460.0 * p2 + 451.0 * a + 288.0 * b) / 1403.0,
            (460.0 * p2 - 891.0 * a - 261.0 * b) / 1403.0,
            (460.0 * p2 - 220.0 * a - 6300.0 * b) / 1403.0,
        ];
        let rgb: [f64; 3] = std::array::from_fn(|i| {
            let v = rgb_a[i] - 0.1;
            let rgb_c = v.signum() * 100.0 / self.f_l
                * spow(27.13 * v.abs() / (400.0 - v.abs()), 1.0 / 0.42);
            rgb_c / self.d_rgb[i]
        });
        mulv(&self.m16_inv, rgb).map(|v| v / 100.0)
    }
}

/// CAM16's post-adaptation response compression.
fn compress(v: f64, f_l: f64) -> f64 {
    let p = spow(f_l * v.abs() / 100.0, 0.42);
    400.0 * v.signum() * p / (27.13 + p) + 0.1
}

fn achromatic(rgb_a: [f64; 3], n_bb: f64) -> f64 {
    (2.0 * rgb_a[0] + rgb_a[1] + rgb_a[2] / 20.0 - 0.305) * n_bb
}

/// CIELAB of an XYZ against a white's XYZ.
pub fn xyz_to_lab(xyz: [f64; 3], white: [f64; 3]) -> [f64; 3] {
    let f = |t: f64| {
        let e = 216.0 / 24389.0;
        let k = 24389.0 / 27.0;
        if t > e {
            t.cbrt()
        } else {
            (k * t + 16.0) / 116.0
        }
    };
    let [fx, fy, fz] = std::array::from_fn(|i| f(xyz[i] / white[i]));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

/// CIEDE2000 between two CIELAB colors, with kL = kC = kH = 1.
pub fn delta_e_2000(lab1: [f64; 3], lab2: [f64; 3]) -> f64 {
    let [l1, a1, b1] = lab1;
    let [l2, a2, b2] = lab2;
    let c1 = a1.hypot(b1);
    let c2 = a2.hypot(b2);
    let cm = 0.5 * (c1 + c2);
    let g = 0.5 * (1.0 - (cm.powi(7) / (cm.powi(7) + 25f64.powi(7))).sqrt());
    let a1p = (1.0 + g) * a1;
    let a2p = (1.0 + g) * a2;
    let c1p = a1p.hypot(b1);
    let c2p = a2p.hypot(b2);
    let hue = |b: f64, a: f64| {
        if a == 0.0 && b == 0.0 {
            0.0
        } else {
            b.atan2(a).to_degrees().rem_euclid(360.0)
        }
    };
    let h1p = hue(b1, a1p);
    let h2p = hue(b2, a2p);
    let dl = l2 - l1;
    let dc = c2p - c1p;
    let dh = if c1p * c2p == 0.0 {
        0.0
    } else {
        let d = h2p - h1p;
        if d > 180.0 {
            d - 360.0
        } else if d < -180.0 {
            d + 360.0
        } else {
            d
        }
    };
    let dhh = 2.0 * (c1p * c2p).sqrt() * (dh.to_radians() / 2.0).sin();
    let lm = 0.5 * (l1 + l2);
    let cmp = 0.5 * (c1p + c2p);
    let hm = if c1p * c2p == 0.0 {
        h1p + h2p
    } else if (h1p - h2p).abs() <= 180.0 {
        0.5 * (h1p + h2p)
    } else if h1p + h2p < 360.0 {
        0.5 * (h1p + h2p + 360.0)
    } else {
        0.5 * (h1p + h2p - 360.0)
    };
    let t = 1.0 - 0.17 * (hm - 30.0).to_radians().cos()
        + 0.24 * (2.0 * hm).to_radians().cos()
        + 0.32 * (3.0 * hm + 6.0).to_radians().cos()
        - 0.20 * (4.0 * hm - 63.0).to_radians().cos();
    let dtheta = 30.0 * (-((hm - 275.0) / 25.0).powi(2)).exp();
    let rc = 2.0 * (cmp.powi(7) / (cmp.powi(7) + 25f64.powi(7))).sqrt();
    let sl = 1.0 + 0.015 * (lm - 50.0).powi(2) / (20.0 + (lm - 50.0).powi(2)).sqrt();
    let sc = 1.0 + 0.045 * cmp;
    let sh = 1.0 + 0.015 * cmp * t;
    let rt = -(2.0 * dtheta.to_radians()).sin() * rc;
    ((dl / sl).powi(2) + (dc / sc).powi(2) + (dhh / sh).powi(2) + rt * (dc / sc) * (dhh / sh))
        .sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 3], b: [f64; 3], tol: f64) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() <= tol)
    }

    #[test]
    fn spaces_send_white_to_their_white() {
        let s = RgbSpace::Rec2020;
        let w = mulv(&s.to_xyz(), [1.0; 3]);
        assert!(close(w, xy_to_xyz(s.white()), 1e-12));
        assert!(close(mulv(&s.from_xyz(), w), [1.0; 3], 1e-12));
        // The rounded spaces come within their rounding of white.
        for s in [RgbSpace::ProPhoto, RgbSpace::Srgb] {
            let w = mulv(&s.to_xyz(), [1.0; 3]);
            assert!(close(w, xy_to_xyz(s.white()), 3e-4), "{s:?}: {w:?}");
            assert!(close(mulv(&s.from_xyz(), w), [1.0; 3], 3e-4), "{s:?}");
        }
        // ProPhoto's rounded matrix against its primaries' own.
        let exact = primaries_matrix(
            [[0.7347, 0.2653], [0.1596, 0.8404], [0.0366, 0.0001]],
            D50_XY,
        );
        for i in 0..3 {
            assert!(
                close(RgbSpace::ProPhoto.to_xyz()[i], exact[i], 2.5e-4),
                "{exact:?}"
            );
        }
        // Rec.2020's matrix, as BT.2087 prints it to four places.
        let m = RgbSpace::Rec2020.to_xyz();
        let want = [
            [0.6370, 0.1446, 0.1689],
            [0.2627, 0.6780, 0.0593],
            [0.0000, 0.0281, 1.0610],
        ];
        for i in 0..3 {
            assert!(close(m[i], want[i], 5e-5), "row {i}: {:?}", m[i]);
        }
        // sRGB's rounded pair is not quite an inverse, as colour-science
        // has it: one part in ten thousand.
        let id = mul(&RgbSpace::Srgb.from_xyz(), &RgbSpace::Srgb.to_xyz());
        assert!(close(id[0], [1.0, 0.0, 0.0], 2e-4));
    }

    #[test]
    fn an_adaptation_maps_white_to_white_and_is_its_own_undoing() {
        for cone in [CAT16, CAT02] {
            let m = adaptation(&cone, D65_XY, D50_XY);
            assert!(close(mulv(&m, xy_to_xyz(D65_XY)), xy_to_xyz(D50_XY), 1e-12));
            let back = mul(&adaptation(&cone, D50_XY, D65_XY), &m);
            for (i, row) in back.iter().enumerate() {
                let mut e = [0.0; 3];
                e[i] = 1.0;
                assert!(close(*row, e, 1e-12));
            }
        }
        // CAT02 from D65 to D50, to four places as it is commonly
        // tabulated.
        let m = adaptation(&CAT02, D65_XY, D50_XY);
        assert!((m[0][0] - 1.0426).abs() < 1e-4, "{m:?}");
        assert!((m[0][2] + 0.0528).abs() < 1e-4, "{m:?}");
        assert!((m[2][2] - 0.7618).abs() < 1e-4, "{m:?}");
    }

    #[test]
    fn srgb_encoding_round_trips() {
        for v in [0.0, 0.001, 0.0031308, 0.18, 0.5, 1.0] {
            assert!((srgb_decode(srgb_encode(v)) - v).abs() < 1e-12);
        }
        assert!((srgb_encode(0.18) - 0.461356).abs() < 1e-6);
    }

    #[test]
    fn an_rgb_is_encoded_through_its_spaces_rounded_matrices() {
        // sRGB white through IEC 61966-2-1's two rounded matrices, by
        // hand: 1.0000149, 1.0000540, 1.0000159; then the curve.
        let want = [1.000_014_9, 1.000_054_05, 1.000_015_85].map(srgb_encode);
        let got = RgbSpace::Srgb.encode_rgb([1.0; 3]);
        assert!(close(got, want, 1e-9), "{got:?} {want:?}");
        assert!(got[1] - srgb_encode(1.0) > 2e-5, "{got:?}");
        // Rec.2020's inverse is exact: the curve alone.
        let rgb = [0.02, 0.18, 0.7];
        let got = RgbSpace::Rec2020.encode_rgb(rgb);
        assert!(close(got, rgb.map(|v| RgbSpace::Rec2020.encode(v)), 1e-12));
    }

    #[test]
    fn each_space_encodes_with_its_own_curve() {
        for v in [0.0, 0.25, 1.0] {
            assert_eq!(RgbSpace::Srgb.encode(v), srgb_encode(v));
        }
        // ROMM: 16 times below 1/512, the 1.8 root above.
        assert_eq!(RgbSpace::ProPhoto.encode(0.001), 0.016);
        assert!((RgbSpace::ProPhoto.encode(0.18) - 0.18f64.powf(1.0 / 1.8)).abs() < 1e-15);
        assert!((RgbSpace::ProPhoto.encode(0.18) - 0.385_7).abs() < 1e-4);
        // BT.2020: 4.5 times below 0.018; mid grey to about 0.409.
        assert_eq!(RgbSpace::Rec2020.encode(0.01), 0.045);
        assert!((RgbSpace::Rec2020.encode(0.18) - 0.409_1).abs() < 1e-4);
        for s in [RgbSpace::Srgb, RgbSpace::ProPhoto, RgbSpace::Rec2020] {
            assert!((s.encode(1.0) - 1.0).abs() < 1e-12, "{s:?}");
            // Each curve meets its line at its break to its constants'
            // rounding, and undoes itself.
            for v in [-0.01, 0.0, 0.0015, 0.002, 0.017, 0.019, 0.18, 0.5, 1.0, 2.0] {
                assert!((s.decode(s.encode(v)) - v).abs() < 1e-12, "{s:?} {v}");
            }
            let mut last = s.encode(-0.01);
            for i in 0..=1000 {
                let e = s.encode(i as f64 / 1000.0);
                assert!(e > last - 4e-4, "{s:?} {i}");
                last = e;
            }
        }
    }

    #[test]
    fn oklab_has_its_published_values() {
        // Ottosson's own table: XYZ to OkLab.
        let cases = [
            ([0.950, 1.000, 1.089], [1.000, 0.000, 0.000]),
            ([1.000, 0.000, 0.000], [0.450, 1.236, -0.019]),
            ([0.000, 1.000, 0.000], [0.922, -0.671, 0.263]),
            ([0.000, 0.000, 1.000], [0.153, -1.415, -0.449]),
        ];
        for (xyz, lab) in cases {
            let got = xyz_to_oklab(xyz);
            assert!(close(got, lab, 1.5e-3), "{xyz:?}: {got:?}");
            assert!(close(oklab_to_xyz(got), xyz, 1e-10));
        }
    }

    #[test]
    fn cam16_ucs_puts_white_at_100_and_inverts() {
        let w = xy_to_xyz(D65_XY);
        let cam = Cam16Ucs::new(w, 64.0, 20.0);
        // White is J' 100. Adapted incompletely (D about 0.84 at 64
        // cd/m²), it keeps a little colorfulness.
        let jw = cam.forward(w);
        assert!((jw[0] - 100.0).abs() < 1e-9, "{jw:?}");
        assert!(jw[1].hypot(jw[2]) < 2.0, "{jw:?}");
        for xyz in [
            [0.2, 0.18, 0.1],
            [0.05, 0.1, 0.4],
            [0.6, 0.4, 0.02],
            [0.01, 0.012, 0.011],
            [0.9, 1.0, 1.1],
        ] {
            let jab = cam.forward(xyz);
            assert!(close(cam.inverse(jab), xyz, 1e-10), "{xyz:?}");
        }
        // Black stays black.
        assert!(close(cam.inverse([0.0, 0.0, 0.0]), [0.0; 3], 1e-12));
    }

    #[test]
    fn cam16_matches_the_papers_worked_example() {
        // colour-science's example for its XYZ_to_CAM16: XYZ (19.01,
        // 20.00, 21.78) under white (95.05, 100.00, 108.88), L_A 318.31,
        // Y_b 20, average surround: J 41.7312079, M 0.1074367, h
        // 217.0679597. We undo the UCS's own formulas to read J and M.
        let cam = Cam16Ucs::new([0.9505, 1.0, 1.0888], 318.31, 20.0);
        let jab = cam.forward([0.1901, 0.2, 0.2178]);
        let j = -jab[0] / (UCS_C1 * jab[0] - 1.0 - 100.0 * UCS_C1);
        let m = (jab[1].hypot(jab[2]) * UCS_C2).exp_m1() / UCS_C2;
        let h = jab[2].atan2(jab[1]).to_degrees().rem_euclid(360.0);
        assert!((j - 41.7312079).abs() < 1e-6, "J {j}");
        assert!((m - 0.1074367).abs() < 1e-6, "M {m}");
        assert!((h - 217.0679597).abs() < 1e-5, "h {h}");
    }

    #[test]
    fn ciede2000_takes_the_short_way_round_the_hue_circle() {
        // Sharma, Wu, and Dalal's table 1, pairs 9 to 15: hues either
        // side of 0/360 against hues near 180, and of 90 against 270,
        // where a mean hue taken the long way round is wrong.
        let cases = [
            ([50.0, 2.4900, -0.0010], [50.0, -2.4900, 0.0009], 7.1792),
            ([50.0, 2.4900, -0.0010], [50.0, -2.4900, 0.0010], 7.1792),
            ([50.0, 2.4900, -0.0010], [50.0, -2.4900, 0.0011], 7.2195),
            ([50.0, 2.4900, -0.0010], [50.0, -2.4900, 0.0012], 7.2195),
            ([50.0, -0.0010, 2.4900], [50.0, 0.0009, -2.4900], 4.8045),
            ([50.0, -0.0010, 2.4900], [50.0, 0.0010, -2.4900], 4.8045),
            ([50.0, -0.0010, 2.4900], [50.0, 0.0011, -2.4900], 4.7461),
        ];
        for (a, b, want) in cases {
            let got = delta_e_2000(a, b);
            assert!((got - want).abs() < 1e-4, "{a:?} {b:?}: {got} vs {want}");
            assert!((delta_e_2000(b, a) - want).abs() < 1e-4);
        }
    }

    #[test]
    fn the_matrices_agree_with_rawcolors() {
        // An independent implementation of the same definitions, given
        // the same whites: CAT02's adaptation and Rec.2020's matrix from
        // its primaries to rounding, ProPhoto's rounded ISO matrix to
        // its four places against the primaries' own.
        use rawcolor::cat::{Cat, adaptation_matrix};
        use rawcolor::chromaticity::Chromaticity;
        let ch = |xy: [f64; 2]| Chromaticity::new(xy[0], xy[1]);
        let near = |a: &M3, b: &[[f64; 3]; 3], tol: f64| {
            (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() <= tol))
        };
        for (from, to) in [
            (D65_XY, D50_XY),
            (D50_XY, D65_XY),
            (D65_XY, [0.4476, 0.4074]),
        ] {
            let ours = adaptation(&CAT02, from, to);
            let theirs = adaptation_matrix(ch(from), ch(to), Cat::Cat02).unwrap();
            assert!(
                near(&ours, &theirs.rows, 1e-12),
                "{ours:?} {:?}",
                theirs.rows
            );
        }
        let rec = rawcolor::rgb::RgbSpace {
            white: ch(D65_XY),
            ..rawcolor::rgb::RgbSpace::REC2020
        };
        let theirs = rec.to_xyz_matrix().unwrap();
        assert!(near(&RgbSpace::Rec2020.to_xyz(), &theirs.rows, 1e-12));
        let theirs = rec.from_xyz_matrix().unwrap();
        assert!(near(&RgbSpace::Rec2020.from_xyz(), &theirs.rows, 1e-12));
        let romm = rawcolor::rgb::RgbSpace {
            white: ch(D50_XY),
            ..rawcolor::rgb::RgbSpace::PROPHOTO
        };
        let theirs = romm.to_xyz_matrix().unwrap();
        assert!(
            near(&RgbSpace::ProPhoto.to_xyz(), &theirs.rows, 2.5e-4),
            "{:?}",
            theirs.rows
        );
        let theirs = romm.from_xyz_matrix().unwrap();
        assert!(
            near(&RgbSpace::ProPhoto.from_xyz(), &theirs.rows, 4e-4),
            "{:?}",
            theirs.rows
        );
    }

    #[test]
    fn ciede2000_meets_sharmas_test_data() {
        // Sharma, Wu, and Dalal's table 1, pairs 1, 7, 17, 25, and 34.
        let cases = [
            ([50.0, 2.6772, -79.7751], [50.0, 0.0, -82.7485], 2.0425),
            ([50.0, 0.0, 0.0], [50.0, -1.0, 2.0], 2.3669),
            ([50.0, 2.5, 0.0], [73.0, 25.0, -18.0], 27.1492),
            (
                [60.2574, -34.0099, 36.2677],
                [60.4626, -34.1751, 39.4387],
                1.2644,
            ),
            (
                [2.0776, 0.0795, -1.1350],
                [0.9033, -0.0636, -0.5514],
                0.9082,
            ),
        ];
        for (a, b, want) in cases {
            let got = delta_e_2000(a, b);
            assert!((got - want).abs() < 1e-4, "{a:?} {b:?}: {got} vs {want}");
            assert!((delta_e_2000(b, a) - want).abs() < 1e-4);
        }
    }
}
