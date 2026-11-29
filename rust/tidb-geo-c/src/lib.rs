//! C ABI bindings for TiFlash and other C/C++ consumers of `tidb-geo`.
//!
//! All exported symbols match `../../include/tidb_geo.h` and guarantee 0
//! differing bits against both Go (`github.com/mjonss/tidb-geo`) and Rust
//! (`tidb-geo`).

use core::slice;
use tidb_geo::{ellipsoid, sphere, wkb};

pub const TIDB_GEO_ABI_VERSION: u32 = 1;

pub const TIDB_GEO_OK: i32 = 0;
pub const TIDB_GEO_ERR_NULL_PTR: i32 = -1;
pub const TIDB_GEO_ERR_INVALID: i32 = -2;
pub const TIDB_GEO_ERR_UNSUPPORTED_VER: i32 = -3;
pub const TIDB_GEO_ERR_BIG_ENDIAN: i32 = -4;
pub const TIDB_GEO_ERR_NOT_POINT: i32 = -5;
pub const TIDB_GEO_ERR_NON_FINITE_COORD: i32 = -6;

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TidbGeoEllipsoid {
    pub a: f64,
    pub b: f64,
    pub f: f64,
}

impl From<TidbGeoEllipsoid> for ellipsoid::Params {
    #[inline]
    fn from(p: TidbGeoEllipsoid) -> Self {
        Self {
            a: p.a,
            b: p.b,
            f: p.f,
        }
    }
}

impl From<ellipsoid::Params> for TidbGeoEllipsoid {
    #[inline]
    fn from(p: ellipsoid::Params) -> Self {
        Self {
            a: p.a,
            b: p.b,
            f: p.f,
        }
    }
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TidbGeoLengthAcc {
    pub sum: f64,
    pub comp: f64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct TidbGeoPoint {
    pub srid: u32,
    pub x: f64,
    pub y: f64,
}

#[inline]
fn map_wkb_err(e: wkb::WkbError) -> i32 {
    match e {
        wkb::WkbError::Invalid => TIDB_GEO_ERR_INVALID,
        wkb::WkbError::UnsupportedVersion => TIDB_GEO_ERR_UNSUPPORTED_VER,
        wkb::WkbError::BigEndianNotAllowed => TIDB_GEO_ERR_BIG_ENDIAN,
        wkb::WkbError::NotPoint => TIDB_GEO_ERR_NOT_POINT,
        wkb::WkbError::NonFiniteCoord => TIDB_GEO_ERR_NON_FINITE_COORD,
    }
}

/// Safely converts `(xy, n_points)` from C into a `&[f64]` of length `2 * n_points`.
/// Returns `None` if `xy` is null with `n_points > 0` or if `n_points * 2` overflows.
#[inline]
unsafe fn xy_slice<'a>(xy: *const f64, n_points: usize) -> Option<&'a [f64]> {
    if n_points == 0 {
        return Some(&[]);
    }
    if xy.is_null() {
        return None;
    }
    let len = n_points.checked_mul(2)?;
    if len > (isize::MAX as usize) / core::mem::size_of::<f64>() {
        return None;
    }
    Some(slice::from_raw_parts(xy, len))
}

#[no_mangle]
pub extern "C" fn tidb_geo_abi_version() -> u32 {
    TIDB_GEO_ABI_VERSION
}

// --- Ellipsoid & sphere helpers ---

#[no_mangle]
pub extern "C" fn tidb_geo_ellipsoid_new(a: f64, inv_f: f64) -> TidbGeoEllipsoid {
    ellipsoid::Params::new(a, inv_f).into()
}

#[no_mangle]
pub extern "C" fn tidb_geo_ellipsoid_wgs84() -> TidbGeoEllipsoid {
    ellipsoid::WGS84.into()
}

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_mean_radius(a: f64, b: f64) -> f64 {
    sphere::mean_radius(a, b)
}

// --- Spherical distance ---

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_distance_rad(
    lon1: f64,
    lat1: f64,
    lon2: f64,
    lat2: f64,
    radius: f64,
) -> f64 {
    sphere::distance_rad(lon1, lat1, lon2, lat2, radius)
}

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_distance_srid0_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    radius: f64,
) -> f64 {
    sphere::distance_srid0_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, radius)
}

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_distance_srid0_default_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
) -> f64 {
    sphere::distance_srid0_default_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg)
}

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_distance_geo_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    deg_to_rad: f64,
    radius: f64,
) -> f64 {
    sphere::distance_geo_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, deg_to_rad, radius)
}

#[no_mangle]
pub extern "C" fn tidb_geo_sphere_distance_wgs84_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
) -> f64 {
    sphere::distance_wgs84_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg)
}

// --- Ellipsoidal Andoyer distance, ST_Length, and azimuth ---

#[no_mangle]
pub extern "C" fn tidb_geo_andoyer_distance_rad(
    lon1: f64,
    lat1: f64,
    lon2: f64,
    lat2: f64,
    p: TidbGeoEllipsoid,
) -> f64 {
    ellipsoid::andoyer_distance_rad(lon1, lat1, lon2, lat2, p.into())
}

#[no_mangle]
pub extern "C" fn tidb_geo_andoyer_distance_unit_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
    deg_to_rad: f64,
    p: TidbGeoEllipsoid,
) -> f64 {
    ellipsoid::andoyer_distance_unit_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg, deg_to_rad, p.into())
}

#[no_mangle]
pub extern "C" fn tidb_geo_andoyer_distance_wgs84_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
) -> f64 {
    ellipsoid::wgs84_distance_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg)
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_andoyer_length_rad(
    xy: *const f64,
    n_points: usize,
    p: TidbGeoEllipsoid,
) -> f64 {
    match xy_slice(xy, n_points) {
        Some(s) => ellipsoid::andoyer_length_rad(s, p.into()),
        None => f64::NAN,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_andoyer_length_unit_deg(
    xy: *const f64,
    n_points: usize,
    deg_to_rad: f64,
    p: TidbGeoEllipsoid,
) -> f64 {
    match xy_slice(xy, n_points) {
        Some(s) => ellipsoid::andoyer_length_unit_deg(s, deg_to_rad, p.into()),
        None => f64::NAN,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_andoyer_length_wgs84_deg(
    xy: *const f64,
    n_points: usize,
) -> f64 {
    match xy_slice(xy, n_points) {
        Some(s) => ellipsoid::wgs84_length_deg(s),
        None => f64::NAN,
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_length_acc_init(acc: *mut TidbGeoLengthAcc) {
    if let Some(a) = acc.as_mut() {
        a.sum = 0.0;
        a.comp = 0.0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_length_acc_add(acc: *mut TidbGeoLengthAcc, d: f64) {
    if let Some(a) = acc.as_mut() {
        let mut inner = ellipsoid::LengthAcc {
            sum: a.sum,
            comp: a.comp,
        };
        inner.add(d);
        a.sum = inner.sum;
        a.comp = inner.comp;
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_length_acc_add_line_rad(
    acc: *mut TidbGeoLengthAcc,
    xy: *const f64,
    n_points: usize,
    p: TidbGeoEllipsoid,
) {
    let Some(a) = acc.as_mut() else {
        return;
    };
    let mut inner = ellipsoid::LengthAcc {
        sum: a.sum,
        comp: a.comp,
    };
    match xy_slice(xy, n_points) {
        Some(s) => inner.add_line_rad(s, p.into()),
        None => {
            inner.sum = f64::NAN;
            inner.comp = 0.0;
        }
    }
    a.sum = inner.sum;
    a.comp = inner.comp;
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_length_acc_add_line_unit_deg(
    acc: *mut TidbGeoLengthAcc,
    xy: *const f64,
    n_points: usize,
    deg_to_rad: f64,
    p: TidbGeoEllipsoid,
) {
    let Some(a) = acc.as_mut() else {
        return;
    };
    let mut inner = ellipsoid::LengthAcc {
        sum: a.sum,
        comp: a.comp,
    };
    match xy_slice(xy, n_points) {
        Some(s) => inner.add_line_unit_deg(s, deg_to_rad, p.into()),
        None => {
            inner.sum = f64::NAN;
            inner.comp = 0.0;
        }
    }
    a.sum = inner.sum;
    a.comp = inner.comp;
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_length_acc_result(acc: *const TidbGeoLengthAcc) -> f64 {
    match acc.as_ref() {
        Some(a) => ellipsoid::LengthAcc {
            sum: a.sum,
            comp: a.comp,
        }
        .result(),
        None => f64::NAN,
    }
}

#[no_mangle]
pub extern "C" fn tidb_geo_azimuth_rad(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    ellipsoid::azimuth_rad(lon1, lat1, lon2, lat2)
}

#[no_mangle]
pub extern "C" fn tidb_geo_azimuth_deg(
    lon1_deg: f64,
    lat1_deg: f64,
    lon2_deg: f64,
    lat2_deg: f64,
) -> f64 {
    ellipsoid::azimuth_deg(lon1_deg, lat1_deg, lon2_deg, lat2_deg)
}

// --- WKB 2D Point codecs ---

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_wkb_decode_stored_point(
    buf: *const u8,
    len: usize,
    out: *mut TidbGeoPoint,
) -> i32 {
    let Some(out_ref) = out.as_mut() else {
        return TIDB_GEO_ERR_NULL_PTR;
    };
    if buf.is_null() {
        return if len == 0 {
            TIDB_GEO_ERR_INVALID
        } else {
            TIDB_GEO_ERR_NULL_PTR
        };
    }
    let bytes = slice::from_raw_parts(buf, len);
    match wkb::decode_stored_point(bytes) {
        Ok(p) => {
            out_ref.srid = p.srid;
            out_ref.x = p.x;
            out_ref.y = p.y;
            TIDB_GEO_OK
        }
        Err(e) => map_wkb_err(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_wkb_encode_stored_point(
    p: TidbGeoPoint,
    out: *mut u8,
) -> i32 {
    if out.is_null() {
        return TIDB_GEO_ERR_NULL_PTR;
    }
    match wkb::encode_stored_point(wkb::Point {
        srid: p.srid,
        x: p.x,
        y: p.y,
    }) {
        Ok(bytes) => {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, wkb::STORED_POINT_SIZE);
            TIDB_GEO_OK
        }
        Err(e) => map_wkb_err(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_wkb_decode_mysql_point(
    buf: *const u8,
    len: usize,
    out: *mut TidbGeoPoint,
) -> i32 {
    let Some(out_ref) = out.as_mut() else {
        return TIDB_GEO_ERR_NULL_PTR;
    };
    if buf.is_null() {
        return if len == 0 {
            TIDB_GEO_ERR_INVALID
        } else {
            TIDB_GEO_ERR_NULL_PTR
        };
    }
    let bytes = slice::from_raw_parts(buf, len);
    match wkb::decode_mysql_point(bytes) {
        Ok(p) => {
            out_ref.srid = p.srid;
            out_ref.x = p.x;
            out_ref.y = p.y;
            TIDB_GEO_OK
        }
        Err(e) => map_wkb_err(e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_wkb_encode_mysql_point(
    p: TidbGeoPoint,
    out: *mut u8,
) -> i32 {
    if out.is_null() {
        return TIDB_GEO_ERR_NULL_PTR;
    }
    match wkb::encode_mysql_point(wkb::Point {
        srid: p.srid,
        x: p.x,
        y: p.y,
    }) {
        Ok(bytes) => {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), out, wkb::MYSQL_POINT_SIZE);
            TIDB_GEO_OK
        }
        Err(e) => map_wkb_err(e),
    }
}

// --- Pinned CORE-MATH (commit b464d7d) binary64 elementary math ---

#[no_mangle]
pub extern "C" fn tidb_geo_cr_sin(x: f64) -> f64 {
    crmath_core::sin(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_cos(x: f64) -> f64 {
    crmath_core::cos(x)
}

#[no_mangle]
pub unsafe extern "C" fn tidb_geo_cr_sincos(x: f64, s: *mut f64, c: *mut f64) {
    let (sv, cv) = crmath_core::sincos(x);
    if let Some(sp) = s.as_mut() {
        *sp = sv;
    }
    if let Some(cp) = c.as_mut() {
        *cp = cv;
    }
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_tan(x: f64) -> f64 {
    crmath_core::tan(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_asin(x: f64) -> f64 {
    crmath_core::asin(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_acos(x: f64) -> f64 {
    crmath_core::acos(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_atan(x: f64) -> f64 {
    crmath_core::atan(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_atan2(y: f64, x: f64) -> f64 {
    crmath_core::atan2(y, x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_atanh(x: f64) -> f64 {
    crmath_core::atanh(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_exp(x: f64) -> f64 {
    crmath_core::exp(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_log(x: f64) -> f64 {
    crmath_core::log(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_log2(x: f64) -> f64 {
    crmath_core::log2(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_log10(x: f64) -> f64 {
    crmath_core::log10(x)
}

#[no_mangle]
pub extern "C" fn tidb_geo_cr_pow(x: f64, y: f64) -> f64 {
    crmath_core::pow(x, y)
}
