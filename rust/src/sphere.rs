//! Deterministic spherical distance (`ST_Distance_Sphere`) backed by CORE-MATH.

/// MySQL / TiDB default mean Earth radius in meters (6370986.0 m).
pub const DEFAULT_RADIUS: f64 = f64::from_bits(0x4158_4daa_8000_0000);

/// Correctly rounded binary64 value of `pi / 180`.
pub const DEG_TO_RAD: f64 = f64::from_bits(0x3f91_df46_a252_9d39);

/// Computes the great-circle distance on a sphere of the given `radius` between
/// `(lon1, lat1)` and `(lon2, lat2)` in radians using the Haversine formula
/// with unfused IEEE 754 operations and correctly rounded trig.
pub fn distance_rad(lon1: f64, lat1: f64, lon2: f64, lat2: f64, radius: f64) -> f64 {
    if lon1.is_nan() || lat1.is_nan() || lon2.is_nan() || lat2.is_nan() || radius.is_nan() {
        return f64::NAN;
    }
    if radius <= 0.0 || radius.is_infinite() {
        return f64::NAN;
    }
    if lon1 == lon2 && lat1 == lat2 {
        return 0.0;
    }
    let d_lat = (lat2 - lat1) * 0.5;
    let d_lon = (lon2 - lon1) * 0.5;
    let sin_d_lat = core_math::sin(d_lat);
    let sin_d_lon = core_math::sin(d_lon);
    let cos_lat1 = core_math::cos(lat1);
    let cos_lat2 = core_math::cos(lat2);
    let sin_d_lat2 = sin_d_lat * sin_d_lat;
    let sin_d_lon2 = sin_d_lon * sin_d_lon;
    let cos_prod = cos_lat1 * cos_lat2;
    let mut a = sin_d_lat2 + (cos_prod * sin_d_lon2);
    if a > 1.0 {
        a = 1.0;
    } else if a <= 0.0 {
        return 0.0;
    }
    let d = (2.0 * radius) * core_math::asin(a.sqrt());
    if d == 0.0 {
        return 0.0;
    }
    d
}

/// Computes spherical distance for degree coordinates `(longitude, latitude)`.
pub fn distance_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    radius: f64,
) -> f64 {
    distance_rad(
        lon1_deg * DEG_TO_RAD,
        lat1_deg * DEG_TO_RAD,
        lon2_deg * DEG_TO_RAD,
        lat2_deg * DEG_TO_RAD,
        radius,
    )
}

/// Computes `ST_Distance_Sphere` using `DEFAULT_RADIUS` (6370986.0 m).
pub fn distance_default_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    distance_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, DEFAULT_RADIUS)
}
