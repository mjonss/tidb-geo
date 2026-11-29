//! Deterministic spherical distance (`ST_Distance_Sphere`) backed by CORE-MATH.

/// Correctly rounded binary64 value of `pi`.
pub const PI: f64 = f64::from_bits(0x4009_21fb_5444_2d18);

/// MySQL default Earth radius in meters for `ST_Distance_Sphere` on SRID 0 (6370986.0 m).
pub const DEFAULT_RADIUS_SRID0: f64 = f64::from_bits(0x4158_4daa_8000_0000);

/// Alias for `DEFAULT_RADIUS_SRID0` (6370986.0 m).
pub const DEFAULT_RADIUS: f64 = DEFAULT_RADIUS_SRID0;

/// WGS 84 mean radius `(2*a + b) / 3` in meters (6371008.771415059 m),
/// matching MySQL's default `ST_Distance_Sphere` radius for SRID 4326.
pub const DEFAULT_RADIUS_WGS84: f64 = f64::from_bits(0x4158_4db0_315e_dd45);

/// MySQL EPSG:4326 angular unit conversion factor
/// (`UNIT["degree", 0.017453292519943278]`).
pub const DEG_TO_RAD_4326: f64 = f64::from_bits(0x3f91_df46_a252_9d34);

/// Converts degrees to radians using MySQL's SRID 0 formula `(deg * PI) / 180.0`.
#[inline]
pub fn deg_to_rad_srid0(deg: f64) -> f64 {
    (deg * PI) / 180.0
}

/// Returns the mean spherical radius `(2*a + b) / 3` for an ellipsoid with
/// semi-major axis `a` and semi-minor axis `b`.
#[inline]
pub fn mean_radius(a: f64, b: f64) -> f64 {
    ((2.0 * a) + b) / 3.0
}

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
    let sin_d_lat = crmath_core::sin(d_lat);
    let sin_d_lon = crmath_core::sin(d_lon);
    let cos_lat1 = crmath_core::cos(lat1);
    let cos_lat2 = crmath_core::cos(lat2);
    let sin_d_lat2 = sin_d_lat * sin_d_lat;
    let sin_d_lon2 = sin_d_lon * sin_d_lon;
    let cos_prod = cos_lat1 * cos_lat2;
    let mut a = sin_d_lat2 + (cos_prod * sin_d_lon2);
    if a > 1.0 {
        a = 1.0;
    } else if a <= 0.0 {
        return 0.0;
    }
    let d = (2.0 * radius) * crmath_core::asin(a.sqrt());
    if d == 0.0 {
        return 0.0;
    }
    d
}

/// Computes `ST_Distance_Sphere` for SRID 0 degree coordinates `(longitude, latitude)`
/// using MySQL's `(deg * PI) / 180.0` conversion and the specified sphere radius.
pub fn distance_srid0_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    radius: f64,
) -> f64 {
    distance_rad(
        deg_to_rad_srid0(lon1_deg),
        deg_to_rad_srid0(lat1_deg),
        deg_to_rad_srid0(lon2_deg),
        deg_to_rad_srid0(lat2_deg),
        radius,
    )
}

/// Computes `ST_Distance_Sphere` on SRID 0 using `DEFAULT_RADIUS_SRID0` (6370986.0 m).
pub fn distance_srid0_default_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
) -> f64 {
    distance_srid0_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, DEFAULT_RADIUS_SRID0)
}

/// Alias for `distance_srid0_deg`.
pub fn distance_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    radius: f64,
) -> f64 {
    distance_srid0_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, radius)
}

/// Alias for `distance_srid0_default_deg`.
pub fn distance_default_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    distance_srid0_default_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg)
}

/// Computes `ST_Distance_Sphere` for geographic SRS degree coordinates
/// `(longitude, latitude)` using the SRS angular unit factor `deg_to_rad`
/// and sphere `radius` in meters.
pub fn distance_geo_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    deg_to_rad: f64,
    radius: f64,
) -> f64 {
    distance_rad(
        lon1_deg * deg_to_rad,
        lat1_deg * deg_to_rad,
        lon2_deg * deg_to_rad,
        lat2_deg * deg_to_rad,
        radius,
    )
}

/// Computes `ST_Distance_Sphere` on SRID 4326 (WGS 84) using MySQL's EPSG:4326
/// degree unit (`DEG_TO_RAD_4326`) and WGS 84 mean radius (`DEFAULT_RADIUS_WGS84`).
pub fn distance_wgs84_deg(lon1_deg: f64, lat1_deg: f64, lon2_deg: f64, lat2_deg: f64) -> f64 {
    distance_geo_deg(
        lon1_deg,
        lat1_deg,
        lon2_deg,
        lat2_deg,
        DEG_TO_RAD_4326,
        DEFAULT_RADIUS_WGS84,
    )
}
