//! Deterministic ellipsoidal distance (Andoyer + Order-1 meridian formulation)
//! and spherical forward azimuth backed by CORE-MATH.
//!
//! Parts of the geographic distance implementation (dispatch, Order-1 meridian
//! arc, Andoyer edge-case guards, and scaled-epsilon equality check) are ported
//! from Boost.Geometry 1.77 (Boost Software License 1.0), which MySQL uses for
//! geographic spatial functions. No MySQL (GPLv2) source code is used. See
//! `../../NOTICE` and `../../THIRD_PARTY_LICENSES`.

/// Correctly rounded binary64 value of `pi`.
pub const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);
/// Correctly rounded binary64 value of `pi/2`.
pub const HALF_PI: f64 = f64::from_bits(0x3ff9_21fb_5444_2d18);
/// Correctly rounded binary64 value of `2*pi`.
pub const TWO_PI: f64 = f64::from_bits(0x4019_21fb_5444_2d18);
/// MySQL EPSG:4326 angular unit conversion factor
/// (`UNIT["degree", 0.017453292519943278]`).
pub const DEG_TO_RAD_4326: f64 = f64::from_bits(0x3f91_df46_a252_9d34);

/// Oblate reference ellipsoid defined by semi-major axis `a` (meters),
/// semi-minor axis `b` (meters), and flattening `f = (a - b) / a` (matching
/// Boost.Geometry's `formula::flattening`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub a: f64,
    pub b: f64,
    pub f: f64,
}

impl Params {
    /// Constructs ellipsoid `Params` from semi-major axis `a` (meters) and
    /// inverse flattening `inv_f` using Boost.Geometry's formulas:
    /// `b = a * (1 - 1/inv_f)` and `f = (a - b) / a`.
    pub fn new(a: f64, inv_f: f64) -> Self {
        let b = a * (1.0 - (1.0 / inv_f));
        let f = (a - b) / a;
        Self { a, b, f }
    }
}

/// WGS 84 reference ellipsoid (EPSG:4326) with Boost.Geometry's derived `b` and
/// `f = (a - b) / a`:
/// `a = 6378137.0 m`, `b = 6356752.314245179 m`, `f = 0.0033528106647475126`.
pub const WGS84: Params = Params {
    a: f64::from_bits(0x4158_54a6_4000_0000),
    b: f64::from_bits(0x4158_3fc4_141c_97d0),
    f: f64::from_bits(0x3f6b_775a_84f3_e172),
};

/// Matches Boost.Geometry's `math::equals(a, b)` with default policy:
/// `|a - b| <= 2^-52 * max(|a|, |b|, 1.0)` for finite inputs.
#[inline]
fn fp_equals(a: f64, b: f64) -> bool {
    if a == b {
        return true;
    }
    if !a.is_finite() || !b.is_finite() {
        return false;
    }
    let mut m = a.abs();
    let ab = b.abs();
    if ab > m {
        m = ab;
    }
    if 1.0 > m {
        m = 1.0;
    }
    (a - b).abs() <= (f64::EPSILON * m)
}

/// Reduces a longitude difference in radians into `(-PI, PI]`.
#[inline]
fn normalize_longitude_rad(mut d: f64) -> f64 {
    if d > PI || d <= -PI {
        d %= TWO_PI;
        if d > PI {
            d -= TWO_PI;
        } else if d <= -PI {
            d += TWO_PI;
        }
    }
    d
}

/// Computes the Order-1 meridian arc length from the equator to latitude `lat`
/// (in radians) on ellipsoid `p`, matching Boost.Geometry's `meridian_inverse<double, 1>`.
#[inline]
fn meridian_arc_order1(lat: f64, p: Params) -> f64 {
    let n = p.f / (2.0 - p.f);
    let m = p.a / (1.0 + n);
    let c2 = -1.5 * n;
    m * (lat + (c2 * crmath_core::sin(2.0 * lat)))
}

/// Computes ellipsoidal surface distance in meters between `(lon1, lat1)` and
/// `(lon2, lat2)` in radians using Boost.Geometry 1.77's geographic distance
/// strategy (Order-1 meridian arc for same/opposite meridians, falling through
/// to the `acos` Andoyer formulation) with unfused IEEE 754 arithmetic and
/// correctly rounded trig.
pub fn andoyer_distance_rad(lon1: f64, lat1: f64, lon2: f64, lat2: f64, p: Params) -> f64 {
    if lon1.is_nan()
        || lat1.is_nan()
        || lon2.is_nan()
        || lat2.is_nan()
        || p.a.is_nan()
        || p.f.is_nan()
    {
        return f64::NAN;
    }
    if p.a <= 0.0 || p.a.is_infinite() {
        return f64::NAN;
    }
    if lon1 == lon2 && lat1 == lat2 {
        return 0.0;
    }

    // Boost.Geometry strategy::distance::geographic checks meridian_inverse
    // (Order 1 for Andoyer) before falling through to andoyer_inverse.
    let diff = normalize_longitude_rad(lon2 - lon1);
    let (lo_lat, hi_lat) = if lat1 > lat2 {
        (lat2, lat1)
    } else {
        (lat1, lat2)
    };
    if fp_equals(diff, 0.0) || (fp_equals(hi_lat, HALF_PI) && fp_equals(lo_lat, -HALF_PI)) {
        let res = (meridian_arc_order1(hi_lat, p) - meridian_arc_order1(lo_lat, p)).abs();
        if res <= 0.0 {
            return 0.0;
        }
        return res;
    }
    if fp_equals(diff.abs(), PI) {
        let lat_sign = if lo_lat + hi_lat < 0.0 { -1.0 } else { 1.0 };
        let pole_term = (lat_sign * 2.0) * meridian_arc_order1(HALF_PI, p);
        let res = ((pole_term - meridian_arc_order1(lo_lat, p)) - meridian_arc_order1(hi_lat, p))
            .abs();
        if res <= 0.0 {
            return 0.0;
        }
        return res;
    }

    // Boost.Geometry andoyer_inverse near-identical guard: avoids acos(1 - eps)
    // returning up to ~13.5 cm of cancellation noise on 1-2 ULP pairs.
    if fp_equals(lon1, lon2) && fp_equals(lat1, lat2) {
        return 0.0;
    }

    let d_lon = lon2 - lon1;
    let cos_d_lon = crmath_core::cos(d_lon);
    let (sin_lat1, cos_lat1) = crmath_core::sincos(lat1);
    let (sin_lat2, cos_lat2) = crmath_core::sincos(lat2);

    let mut cos_d = (sin_lat1 * sin_lat2) + ((cos_lat1 * cos_lat2) * cos_d_lon);
    if cos_d < -1.0 {
        cos_d = -1.0;
    } else if cos_d > 1.0 {
        cos_d = 1.0;
    }

    let d = crmath_core::acos(cos_d);
    let sin_d = crmath_core::sin(d);

    let k_diff = sin_lat1 - sin_lat2;
    let k = k_diff * k_diff;
    let l_sum = sin_lat1 + sin_lat2;
    let l = l_sum * l_sum;
    let three_sin_d = 3.0 * sin_d;

    let one_minus_cos_d = 1.0 - cos_d;
    let one_plus_cos_d = 1.0 + cos_d;

    // Boost.Geometry uses math::equals(x, 0) with machine epsilon (2^-52).
    // Using != 0.0 lets 1 + cos_d = 2^-52 near antipodes blow up G*L.
    const EPS: f64 = f64::EPSILON; // 0x1p-52
    let h = if one_minus_cos_d > EPS {
        (d + three_sin_d) / one_minus_cos_d
    } else {
        0.0
    };
    let g = if one_plus_cos_d > EPS {
        (d - three_sin_d) / one_plus_cos_d
    } else {
        0.0
    };

    let dd = -(p.f / 4.0) * ((h * k) + (g * l));
    let res = p.a * (d + dd);
    if res <= 0.0 {
        return 0.0;
    }
    res
}

/// Computes Andoyer ellipsoidal distance for geographic degree coordinates
/// `(longitude, latitude)` using the specified angular unit factor `deg_to_rad`.
pub fn andoyer_distance_unit_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    deg_to_rad: f64,
    p: Params,
) -> f64 {
    andoyer_distance_rad(
        lon1_deg * deg_to_rad,
        lat1_deg * deg_to_rad,
        lon2_deg * deg_to_rad,
        lat2_deg * deg_to_rad,
        p,
    )
}

/// Computes Andoyer ellipsoidal distance for degree coordinates `(longitude, latitude)`
/// using MySQL's EPSG:4326 angular unit (`DEG_TO_RAD_4326`).
pub fn andoyer_distance_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    p: Params,
) -> f64 {
    andoyer_distance_unit_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, DEG_TO_RAD_4326, p)
}

/// Computes Andoyer distance on WGS 84 for degree coordinates `(longitude, latitude)`
/// using MySQL's EPSG:4326 degree unit.
pub fn wgs84_distance_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    andoyer_distance_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, WGS84)
}

/// Computes the initial spherical forward azimuth in radians in `[0, 2*pi)` from
/// `(lon1, lat1)` to `(lon2, lat2)` (in radians), measured clockwise from north.
pub fn azimuth_rad(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    if lon1.is_nan() || lat1.is_nan() || lon2.is_nan() || lat2.is_nan() {
        return f64::NAN;
    }
    if lon1 == lon2 && lat1 == lat2 {
        return f64::NAN;
    }
    let d_lon = lon2 - lon1;
    let (sin_d_lon, cos_d_lon) = crmath_core::sincos(d_lon);
    let (sin_lat1, cos_lat1) = crmath_core::sincos(lat1);
    let (sin_lat2, cos_lat2) = crmath_core::sincos(lat2);

    let y = sin_d_lon * cos_lat2;
    let x = (cos_lat1 * sin_lat2) - ((sin_lat1 * cos_lat2) * cos_d_lon);
    if x == 0.0 && y == 0.0 {
        return f64::NAN;
    }
    let mut az = crmath_core::atan2(y, x);
    if az < 0.0 {
        az += TWO_PI;
        if az >= TWO_PI {
            az = 0.0;
        }
    }
    if az == 0.0 {
        return 0.0;
    }
    az
}

/// Computes initial spherical forward azimuth in radians in `[0, 2*pi)` for
/// degree coordinates using MySQL's EPSG:4326 angular unit (`DEG_TO_RAD_4326`).
pub fn azimuth_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    azimuth_rad(
        lon1_deg * DEG_TO_RAD_4326,
        lat1_deg * DEG_TO_RAD_4326,
        lon2_deg * DEG_TO_RAD_4326,
        lat2_deg * DEG_TO_RAD_4326,
    )
}

/// Accumulates segment lengths using Neumaier compensated summation (two-word
/// binary64, ~106-bit effective precision) with unfused IEEE 754 arithmetic.
///
/// Boost.Geometry's `length` (used by MySQL) promotes `double` coordinates to
/// `long double` during accumulation (80-bit on Linux x86_64, 128-bit on Linux
/// aarch64, 64-bit on macOS arm64). Neumaier summation guarantees deterministic
/// bit-identity across all CPUs, OSes, and languages while matching
/// Boost.Geometry within 0-1 ULP even on mixed-scale paths.
#[derive(Debug, Clone, Copy, Default)]
pub struct LengthAcc {
    pub sum: f64,
    pub comp: f64,
}

impl LengthAcc {
    #[inline]
    pub const fn new() -> Self {
        Self {
            sum: 0.0,
            comp: 0.0,
        }
    }

    /// Adds a non-negative segment distance `d` to the accumulator.
    #[inline]
    pub fn add(&mut self, d: f64) {
        if d.is_nan() || self.sum.is_nan() {
            self.sum = f64::NAN;
            self.comp = 0.0;
            return;
        }
        if d.is_infinite() || self.sum.is_infinite() {
            self.sum += d;
            self.comp = 0.0;
            return;
        }
        let t = self.sum + d;
        if self.sum >= d {
            self.comp += (self.sum - t) + d;
        } else {
            self.comp += (d - t) + self.sum;
        }
        self.sum = t;
    }

    /// Accumulates the ellipsoidal Andoyer length in meters of a polyline given
    /// as interleaved radian coordinates `[lon0, lat0, lon1, lat1, ...]`.
    pub fn add_line_rad(&mut self, xy: &[f64], p: Params) {
        if xy.len() % 2 != 0 || p.a.is_nan() || p.f.is_nan() || p.a <= 0.0 || p.a.is_infinite() {
            self.sum = f64::NAN;
            self.comp = 0.0;
            return;
        }
        if xy.len() < 4 {
            for &v in xy {
                if v.is_nan() {
                    self.sum = f64::NAN;
                    self.comp = 0.0;
                    return;
                }
            }
            return;
        }
        let mut lon1 = xy[0];
        let mut lat1 = xy[1];
        let mut i = 2;
        while i < xy.len() {
            let lon2 = xy[i];
            let lat2 = xy[i + 1];
            let d = andoyer_distance_rad(lon1, lat1, lon2, lat2, p);
            self.add(d);
            if self.sum.is_nan() {
                return;
            }
            lon1 = lon2;
            lat1 = lat2;
            i += 2;
        }
    }

    /// Accumulates the ellipsoidal Andoyer length in meters of a polyline given
    /// as interleaved angular coordinates `[lon0, lat0, ...]` converted to
    /// radians via `coord * deg_to_rad`.
    pub fn add_line_unit_deg(&mut self, xy: &[f64], deg_to_rad: f64, p: Params) {
        if xy.len() % 2 != 0
            || deg_to_rad.is_nan()
            || p.a.is_nan()
            || p.f.is_nan()
            || p.a <= 0.0
            || p.a.is_infinite()
        {
            self.sum = f64::NAN;
            self.comp = 0.0;
            return;
        }
        if xy.len() < 4 {
            for &v in xy {
                if v.is_nan() {
                    self.sum = f64::NAN;
                    self.comp = 0.0;
                    return;
                }
            }
            return;
        }
        let mut lon1 = xy[0] * deg_to_rad;
        let mut lat1 = xy[1] * deg_to_rad;
        let mut i = 2;
        while i < xy.len() {
            let lon2 = xy[i] * deg_to_rad;
            let lat2 = xy[i + 1] * deg_to_rad;
            let d = andoyer_distance_rad(lon1, lat1, lon2, lat2, p);
            self.add(d);
            if self.sum.is_nan() {
                return;
            }
            lon1 = lon2;
            lat1 = lat2;
            i += 2;
        }
    }

    /// Returns the accumulated length in meters, canonicalizing `-0.0` to `+0.0`.
    #[inline]
    pub fn result(&self) -> f64 {
        if self.sum.is_nan() {
            return f64::NAN;
        }
        let res = self.sum + self.comp;
        if res <= 0.0 {
            return 0.0;
        }
        res
    }
}

/// Computes the ellipsoidal length in meters of a polyline given as interleaved
/// radian coordinates `[lon0, lat0, lon1, lat1, ...]` on reference ellipsoid `p`.
pub fn andoyer_length_rad(xy: &[f64], p: Params) -> f64 {
    let mut acc = LengthAcc::new();
    acc.add_line_rad(xy, p);
    acc.result()
}

/// Computes the ellipsoidal length in meters of a polyline given as interleaved
/// angular coordinates `[lon0, lat0, ...]` converted via `coord * deg_to_rad`
/// on reference ellipsoid `p`.
pub fn andoyer_length_unit_deg(xy: &[f64], deg_to_rad: f64, p: Params) -> f64 {
    let mut acc = LengthAcc::new();
    acc.add_line_unit_deg(xy, deg_to_rad, p);
    acc.result()
}

/// Computes the ellipsoidal length in meters of a polyline given as interleaved
/// degree coordinates `[lon0, lat0, ...]` using `DEG_TO_RAD_4326` on ellipsoid `p`.
pub fn andoyer_length_deg(xy: &[f64], p: Params) -> f64 {
    andoyer_length_unit_deg(xy, DEG_TO_RAD_4326, p)
}

/// Computes `ST_Length` on SRID 4326 (WGS 84) in meters for a polyline given as
/// interleaved degree coordinates `[lon0, lat0, ...]`.
pub fn wgs84_length_deg(xy: &[f64]) -> f64 {
    andoyer_length_unit_deg(xy, DEG_TO_RAD_4326, WGS84)
}
