//! Deterministic ellipsoidal distance (Andoyer's formula) and forward azimuth
//! backed by CORE-MATH.

/// Correctly rounded binary64 value of `pi`.
pub const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);
/// Correctly rounded binary64 value of `2*pi`.
pub const TWO_PI: f64 = f64::from_bits(0x4019_21fb_5444_2d18);
/// Correctly rounded binary64 value of `pi / 180`.
pub const DEG_TO_RAD: f64 = f64::from_bits(0x3f91_df46_a252_9d39);

/// Oblate reference ellipsoid defined by semi-major axis `a` (meters) and
/// flattening `f = 1 / inv_f`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    pub a: f64,
    pub f: f64,
}

/// WGS 84 reference ellipsoid (EPSG:4326): `a = 6378137.0 m`, `f = 1 / 298.257223563`.
pub const WGS84: Params = Params {
    a: f64::from_bits(0x4158_54a6_4000_0000),
    f: f64::from_bits(0x3f6b_775a_84f3_e128),
};

/// Computes ellipsoidal surface distance in meters between `(lon1, lat1)` and
/// `(lon2, lat2)` in radians using Andoyer's formula with unfused IEEE 754
/// arithmetic and correctly rounded trig.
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

    let f_mid = (lat1 + lat2) * 0.5;
    let g_half = (lat1 - lat2) * 0.5;
    let l_half = (lon1 - lon2) * 0.5;

    let (sin_f, cos_f) = core_math::sincos(f_mid);
    let (sin_g, cos_g) = core_math::sincos(g_half);
    let (sin_l, cos_l) = core_math::sincos(l_half);

    let sin_g2 = sin_g * sin_g;
    let cos_g2 = cos_g * cos_g;
    let sin_f2 = sin_f * sin_f;
    let cos_f2 = cos_f * cos_f;
    let sin_l2 = sin_l * sin_l;
    let cos_l2 = cos_l * cos_l;

    let s = (sin_g2 * cos_l2) + (cos_f2 * sin_l2);
    let c = (cos_g2 * cos_l2) + (sin_f2 * sin_l2);
    if s == 0.0 {
        return 0.0;
    }
    if c == 0.0 {
        return PI * p.a;
    }

    let omega = core_math::atan((s / c).sqrt());
    if omega == 0.0 {
        return 0.0;
    }
    let r = (s * c).sqrt() / omega;
    let d = (2.0 * omega) * p.a;
    let h1 = ((3.0 * r) - 1.0) / (2.0 * c);
    let h2 = ((3.0 * r) + 1.0) / (2.0 * s);
    let term1 = h1 * (sin_f2 * cos_g2);
    let term2 = h2 * (cos_f2 * sin_g2);
    let corr = 1.0 + (p.f * (term1 - term2));
    let res = d * corr;
    if res <= 0.0 {
        return 0.0;
    }
    res
}

/// Computes Andoyer ellipsoidal distance for degree coordinates `(longitude, latitude)`.
pub fn andoyer_distance_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    p: Params,
) -> f64 {
    andoyer_distance_rad(
        lon1_deg * DEG_TO_RAD,
        lat1_deg * DEG_TO_RAD,
        lon2_deg * DEG_TO_RAD,
        lat2_deg * DEG_TO_RAD,
        p,
    )
}

/// Computes Andoyer distance on WGS 84 for degree coordinates `(longitude, latitude)`.
pub fn wgs84_distance_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    andoyer_distance_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, WGS84)
}

/// Computes the initial forward azimuth in radians in `[0, 2*pi)` from
/// `(lon1, lat1)` to `(lon2, lat2)` (in radians), measured clockwise from north.
pub fn azimuth_rad(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    if lon1.is_nan() || lat1.is_nan() || lon2.is_nan() || lat2.is_nan() {
        return f64::NAN;
    }
    if lon1 == lon2 && lat1 == lat2 {
        return f64::NAN;
    }
    let d_lon = lon2 - lon1;
    let (sin_d_lon, cos_d_lon) = core_math::sincos(d_lon);
    let (sin_lat1, cos_lat1) = core_math::sincos(lat1);
    let (sin_lat2, cos_lat2) = core_math::sincos(lat2);

    let y = sin_d_lon * cos_lat2;
    let x = (cos_lat1 * sin_lat2) - ((sin_lat1 * cos_lat2) * cos_d_lon);
    if x == 0.0 && y == 0.0 {
        return f64::NAN;
    }
    let mut az = core_math::atan2(y, x);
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

/// Computes initial forward azimuth in radians in `[0, 2*pi)` for degree coordinates.
pub fn azimuth_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    azimuth_rad(
        lon1_deg * DEG_TO_RAD,
        lat1_deg * DEG_TO_RAD,
        lon2_deg * DEG_TO_RAD,
        lat2_deg * DEG_TO_RAD,
    )
}
