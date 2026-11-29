// Package wkb implements zero-allocation binary codecs for 2D Point geometries
// in TiDB's stored v1 format (Decision 75/76), MySQL/bare wire format, and
// standard OGC WKB.
//
// Format layouts (2D Point):
//   - Bare / MySQL wire (25 bytes): [srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]
//   - Stored v1 (26 bytes):         [0x01][bare (25 bytes)]
//                                 = [0x01][srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE]
//   - Plain OGC WKB (21 bytes):     [byteOrder 0x00|0x01][type=1][x f64][y f64]
//
// Notice that stored[1:] is byte-for-byte identical to the bare / MySQL wire
// representation (EWKB Z/M flags are permitted in the general bare format,
// with no EWKB SRID flag; this package validates 2D Point values specifically).
// On geographic spatial reference systems (such as SRID 4326), X is longitude
// and Y is latitude (longitude-first, matching MySQL and TiDB storage).
package wkb

import (
	"encoding/binary"
	"errors"
	"math"
)

const (
	// Version1 is the version prefix byte for TiDB's stored geometry format.
	Version1 byte = 0x01

	// ByteOrderBigEndian is the OGC WKB big-endian (XDR) marker.
	ByteOrderBigEndian byte = 0x00
	// ByteOrderLittleEndian is the OGC WKB little-endian (NDR) marker.
	ByteOrderLittleEndian byte = 0x01

	// TypePoint is the OGC WKB 2D Point geometry type code (no Z, M, or SRID flags).
	TypePoint uint32 = 0x00000001
	// FlagSRID is the PostGIS EWKB SRID flag (disallowed in bare and stored v1).
	FlagSRID uint32 = 0x20000000

	// StoredPointSize is the exact byte length of a stored v1 2D Point (1 + 25).
	StoredPointSize = 26
	// MySQLPointSize is the exact byte length of a bare / MySQL wire 2D Point.
	MySQLPointSize = 25
	// WKBPointSize is the exact byte length of a plain OGC WKB 2D Point.
	WKBPointSize = 21
)

var (
	// ErrInvalid indicates malformed or truncated geometry bytes.
	ErrInvalid = errors.New("wkb: invalid geometry bytes")
	// ErrUnsupportedVersion indicates an unknown stored format version byte.
	ErrUnsupportedVersion = errors.New("wkb: unsupported stored format version")
	// ErrNotPoint indicates valid framing for a non-2D-Point geometry type.
	ErrNotPoint = errors.New("wkb: geometry is not a 2D point")
	// ErrNonFiniteCoord indicates NaN or Inf coordinate values.
	ErrNonFiniteCoord = errors.New("wkb: non-finite coordinate")
	// ErrBigEndianNotAllowed indicates big-endian byte order where little-endian is required.
	ErrBigEndianNotAllowed = errors.New("wkb: big-endian byte order not allowed")
)

// Point represents a 2D point with its spatial reference identifier.
// For geographic SRS (e.g. SRID 4326), X is longitude and Y is latitude in degrees.
type Point struct {
	SRID uint32
	X    float64
	Y    float64
}

func isFinite(v float64) bool {
	return !math.IsNaN(v) && !math.IsInf(v, 0)
}

// DecodeStoredPoint decodes a 26-byte TiDB stored v1 2D Point without allocating.
// Layout: [0x01][srid u32 LE][0x01][type=0x00000001 LE][x f64 LE][y f64 LE].
func DecodeStoredPoint(b []byte) (Point, error) {
	if len(b) < 1 {
		return Point{}, ErrInvalid
	}
	if b[0] != Version1 {
		return Point{}, ErrUnsupportedVersion
	}
	return DecodeMySQLPoint(b[1:])
}

// AppendStoredPoint appends a 26-byte TiDB stored v1 2D Point to dst.
func AppendStoredPoint(dst []byte, p Point) ([]byte, error) {
	if !isFinite(p.X) || !isFinite(p.Y) {
		return nil, ErrNonFiniteCoord
	}
	var buf [StoredPointSize]byte
	buf[0] = Version1
	binary.LittleEndian.PutUint32(buf[1:5], p.SRID)
	buf[5] = ByteOrderLittleEndian
	binary.LittleEndian.PutUint32(buf[6:10], TypePoint)
	binary.LittleEndian.PutUint64(buf[10:18], math.Float64bits(p.X))
	binary.LittleEndian.PutUint64(buf[18:26], math.Float64bits(p.Y))
	return append(dst, buf[:]...), nil
}

// DecodeMySQLPoint decodes a 25-byte bare / MySQL wire format 2D Point without
// allocating. Matches MySQL 9.7 / TiDB geo-codec: requires little-endian byte
// order and rejects the EWKB SRID flag in the type word.
func DecodeMySQLPoint(b []byte) (Point, error) {
	if len(b) != MySQLPointSize {
		return Point{}, ErrInvalid
	}
	if b[4] != ByteOrderLittleEndian {
		if b[4] == ByteOrderBigEndian {
			return Point{}, ErrBigEndianNotAllowed
		}
		return Point{}, ErrInvalid
	}
	typ := binary.LittleEndian.Uint32(b[5:9])
	if typ != TypePoint {
		if (typ & FlagSRID) != 0 {
			return Point{}, ErrInvalid
		}
		return Point{}, ErrNotPoint
	}
	srid := binary.LittleEndian.Uint32(b[0:4])
	x := math.Float64frombits(binary.LittleEndian.Uint64(b[9:17]))
	y := math.Float64frombits(binary.LittleEndian.Uint64(b[17:25]))
	if !isFinite(x) || !isFinite(y) {
		return Point{}, ErrNonFiniteCoord
	}
	return Point{SRID: srid, X: x, Y: y}, nil
}

// AppendMySQLPoint appends a 25-byte bare / MySQL wire format 2D Point to dst.
func AppendMySQLPoint(dst []byte, p Point) ([]byte, error) {
	if !isFinite(p.X) || !isFinite(p.Y) {
		return nil, ErrNonFiniteCoord
	}
	var buf [MySQLPointSize]byte
	binary.LittleEndian.PutUint32(buf[0:4], p.SRID)
	buf[4] = ByteOrderLittleEndian
	binary.LittleEndian.PutUint32(buf[5:9], TypePoint)
	binary.LittleEndian.PutUint64(buf[9:17], math.Float64bits(p.X))
	binary.LittleEndian.PutUint64(buf[17:25], math.Float64bits(p.Y))
	return append(dst, buf[:]...), nil
}

// DecodeWKBPoint decodes a 21-byte plain OGC WKB 2D Point (little- or big-endian).
func DecodeWKBPoint(b []byte) (x, y float64, err error) {
	if len(b) != WKBPointSize {
		return 0, 0, ErrInvalid
	}
	var bo binary.ByteOrder
	switch b[0] {
	case ByteOrderLittleEndian:
		bo = binary.LittleEndian
	case ByteOrderBigEndian:
		bo = binary.BigEndian
	default:
		return 0, 0, ErrInvalid
	}
	typ := bo.Uint32(b[1:5])
	if typ != TypePoint {
		return 0, 0, ErrNotPoint
	}
	x = math.Float64frombits(bo.Uint64(b[5:13]))
	y = math.Float64frombits(bo.Uint64(b[13:21]))
	if !isFinite(x) || !isFinite(y) {
		return 0, 0, ErrNonFiniteCoord
	}
	return x, y, nil
}

// AppendWKBPoint appends a 21-byte little-endian plain OGC WKB 2D Point to dst.
func AppendWKBPoint(dst []byte, x, y float64) ([]byte, error) {
	if !isFinite(x) || !isFinite(y) {
		return nil, ErrNonFiniteCoord
	}
	var buf [WKBPointSize]byte
	buf[0] = ByteOrderLittleEndian
	binary.LittleEndian.PutUint32(buf[1:5], TypePoint)
	binary.LittleEndian.PutUint64(buf[5:13], math.Float64bits(x))
	binary.LittleEndian.PutUint64(buf[13:21], math.Float64bits(y))
	return append(dst, buf[:]...), nil
}

// StoredToMySQLPoint validates a 26-byte stored v1 Point and appends its 25-byte
// bare / MySQL representation (identical to stored[1:]).
func StoredToMySQLPoint(dst []byte, stored []byte) ([]byte, error) {
	if _, err := DecodeStoredPoint(stored); err != nil {
		return nil, err
	}
	return append(dst, stored[1:]...), nil
}

// MySQLToStoredPoint validates a 25-byte bare / MySQL Point and appends the
// 26-byte stored v1 representation ([Version1] + mysql).
func MySQLToStoredPoint(dst []byte, mysql []byte) ([]byte, error) {
	if _, err := DecodeMySQLPoint(mysql); err != nil {
		return nil, err
	}
	dst = append(dst, Version1)
	return append(dst, mysql...), nil
}
