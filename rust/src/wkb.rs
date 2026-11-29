//! Zero-allocation binary codecs for 2D Point geometries in TiDB's stored EWKB
//! v1 format, MySQL's wire geometry format, and standard OGC WKB.

use core::fmt;

pub const VERSION1: u8 = 0x01;
pub const BYTE_ORDER_BIG_ENDIAN: u8 = 0x00;
pub const BYTE_ORDER_LITTLE_ENDIAN: u8 = 0x01;

pub const TYPE_POINT: u32 = 0x0000_0001;
pub const FLAG_SRID: u32 = 0x2000_0000;
pub const TYPE_POINT_SRID: u32 = TYPE_POINT | FLAG_SRID;

pub const STORED_POINT_SIZE: usize = 26;
pub const MYSQL_POINT_SIZE: usize = 25;
pub const WKB_POINT_SIZE: usize = 21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WkbError {
    Invalid,
    UnsupportedVersion,
    NotPoint,
    NonFiniteCoord,
    BigEndianNotAllowed,
}

impl fmt::Display for WkbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WkbError::Invalid => f.write_str("wkb: invalid geometry bytes"),
            WkbError::UnsupportedVersion => f.write_str("wkb: unsupported stored format version"),
            WkbError::NotPoint => f.write_str("wkb: geometry is not a 2D point"),
            WkbError::NonFiniteCoord => f.write_str("wkb: non-finite coordinate"),
            WkbError::BigEndianNotAllowed => {
                f.write_str("wkb: big-endian byte order not allowed")
            }
        }
    }
}

impl std::error::Error for WkbError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    pub srid: u32,
    pub x: f64,
    pub y: f64,
}

#[inline]
fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

#[inline]
fn read_u32_be(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

#[inline]
fn read_f64_le(b: &[u8]) -> f64 {
    f64::from_bits(u64::from_le_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

#[inline]
fn read_f64_be(b: &[u8]) -> f64 {
    f64::from_bits(u64::from_be_bytes([
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
    ]))
}

/// Decodes a 26-byte TiDB stored v1 2D Point without allocating.
pub fn decode_stored_point(b: &[u8]) -> Result<Point, WkbError> {
    if b.is_empty() {
        return Err(WkbError::Invalid);
    }
    if b[0] != VERSION1 {
        return Err(WkbError::UnsupportedVersion);
    }
    if b.len() != STORED_POINT_SIZE {
        return Err(WkbError::Invalid);
    }
    if b[1] != BYTE_ORDER_LITTLE_ENDIAN {
        if b[1] == BYTE_ORDER_BIG_ENDIAN {
            return Err(WkbError::BigEndianNotAllowed);
        }
        return Err(WkbError::Invalid);
    }
    let typ = read_u32_le(&b[2..6]);
    if typ != TYPE_POINT_SRID {
        if (typ & FLAG_SRID) == 0 {
            return Err(WkbError::Invalid);
        }
        return Err(WkbError::NotPoint);
    }
    let srid = read_u32_le(&b[6..10]);
    let x = read_f64_le(&b[10..18]);
    let y = read_f64_le(&b[18..26]);
    if !x.is_finite() || !y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    Ok(Point { srid, x, y })
}

/// Encodes a 26-byte TiDB stored v1 2D Point into a fixed stack array.
pub fn encode_stored_point(p: Point) -> Result<[u8; STORED_POINT_SIZE], WkbError> {
    if !p.x.is_finite() || !p.y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    let mut buf = [0u8; STORED_POINT_SIZE];
    buf[0] = VERSION1;
    buf[1] = BYTE_ORDER_LITTLE_ENDIAN;
    buf[2..6].copy_from_slice(&TYPE_POINT_SRID.to_le_bytes());
    buf[6..10].copy_from_slice(&p.srid.to_le_bytes());
    buf[10..18].copy_from_slice(&p.x.to_bits().to_le_bytes());
    buf[18..26].copy_from_slice(&p.y.to_bits().to_le_bytes());
    Ok(buf)
}

/// Decodes a 25-byte MySQL wire format 2D Point without allocating.
pub fn decode_mysql_point(b: &[u8]) -> Result<Point, WkbError> {
    if b.len() != MYSQL_POINT_SIZE {
        return Err(WkbError::Invalid);
    }
    if b[4] != BYTE_ORDER_LITTLE_ENDIAN {
        if b[4] == BYTE_ORDER_BIG_ENDIAN {
            return Err(WkbError::BigEndianNotAllowed);
        }
        return Err(WkbError::Invalid);
    }
    let typ = read_u32_le(&b[5..9]);
    if typ != TYPE_POINT {
        return Err(WkbError::NotPoint);
    }
    let srid = read_u32_le(&b[0..4]);
    let x = read_f64_le(&b[9..17]);
    let y = read_f64_le(&b[17..25]);
    if !x.is_finite() || !y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    Ok(Point { srid, x, y })
}

/// Encodes a 25-byte MySQL wire format 2D Point into a fixed stack array.
pub fn encode_mysql_point(p: Point) -> Result<[u8; MYSQL_POINT_SIZE], WkbError> {
    if !p.x.is_finite() || !p.y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    let mut buf = [0u8; MYSQL_POINT_SIZE];
    buf[0..4].copy_from_slice(&p.srid.to_le_bytes());
    buf[4] = BYTE_ORDER_LITTLE_ENDIAN;
    buf[5..9].copy_from_slice(&TYPE_POINT.to_le_bytes());
    buf[9..17].copy_from_slice(&p.x.to_bits().to_le_bytes());
    buf[17..25].copy_from_slice(&p.y.to_bits().to_le_bytes());
    Ok(buf)
}

/// Decodes a 21-byte plain OGC WKB 2D Point (little- or big-endian).
pub fn decode_wkb_point(b: &[u8]) -> Result<(f64, f64), WkbError> {
    if b.len() != WKB_POINT_SIZE {
        return Err(WkbError::Invalid);
    }
    let (typ, x, y) = match b[0] {
        BYTE_ORDER_LITTLE_ENDIAN => (
            read_u32_le(&b[1..5]),
            read_f64_le(&b[5..13]),
            read_f64_le(&b[13..21]),
        ),
        BYTE_ORDER_BIG_ENDIAN => (
            read_u32_be(&b[1..5]),
            read_f64_be(&b[5..13]),
            read_f64_be(&b[13..21]),
        ),
        _ => return Err(WkbError::Invalid),
    };
    if typ != TYPE_POINT {
        return Err(WkbError::NotPoint);
    }
    if !x.is_finite() || !y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    Ok((x, y))
}

/// Encodes a 21-byte little-endian plain OGC WKB 2D Point.
pub fn encode_wkb_point(x: f64, y: f64) -> Result<[u8; WKB_POINT_SIZE], WkbError> {
    if !x.is_finite() || !y.is_finite() {
        return Err(WkbError::NonFiniteCoord);
    }
    let mut buf = [0u8; WKB_POINT_SIZE];
    buf[0] = BYTE_ORDER_LITTLE_ENDIAN;
    buf[1..5].copy_from_slice(&TYPE_POINT.to_le_bytes());
    buf[5..13].copy_from_slice(&x.to_bits().to_le_bytes());
    buf[13..21].copy_from_slice(&y.to_bits().to_le_bytes());
    Ok(buf)
}

/// Rewrites a validated 26-byte stored v1 Point into a 25-byte MySQL wire Point.
pub fn stored_to_mysql_point(stored: &[u8]) -> Result<[u8; MYSQL_POINT_SIZE], WkbError> {
    let p = decode_stored_point(stored)?;
    encode_mysql_point(p)
}

/// Rewrites a validated 25-byte MySQL wire Point into a 26-byte stored v1 Point.
pub fn mysql_to_stored_point(mysql: &[u8]) -> Result<[u8; STORED_POINT_SIZE], WkbError> {
    let p = decode_mysql_point(mysql)?;
    encode_stored_point(p)
}
