package wkb

import (
	"bytes"
	"encoding/binary"
	"errors"
	"math"
	"testing"
)

func TestPointRoundTripsAndConversions(t *testing.T) {
	points := []Point{
		{SRID: 0, X: 0.0, Y: 0.0},
		{SRID: 4326, X: 18.0686, Y: 59.3293},   // Stockholm (lon, lat)
		{SRID: 4326, X: -122.4194, Y: 37.7749}, // San Francisco
		{SRID: 4326, X: -180.0, Y: -90.0},      // extreme corners
		{SRID: 4326, X: 180.0, Y: 90.0},
		{SRID: 3857, X: math.Copysign(0, -1), Y: 0}, // -0.0 bit preservation
	}

	for _, p := range points {
		stored, err := AppendStoredPoint(nil, p)
		if err != nil {
			t.Fatalf("AppendStoredPoint(%+v): %v", p, err)
		}
		if len(stored) != StoredPointSize {
			t.Fatalf("stored len=%d, want %d", len(stored), StoredPointSize)
		}
		got, err := DecodeStoredPoint(stored)
		if err != nil {
			t.Fatalf("DecodeStoredPoint: %v", err)
		}
		if got.SRID != p.SRID || math.Float64bits(got.X) != math.Float64bits(p.X) || math.Float64bits(got.Y) != math.Float64bits(p.Y) {
			t.Fatalf("stored round-trip mismatch: got %+v, want %+v", got, p)
		}

		mysqlBytes, err := StoredToMySQLPoint(nil, stored)
		if err != nil {
			t.Fatalf("StoredToMySQLPoint: %v", err)
		}
		if len(mysqlBytes) != MySQLPointSize {
			t.Fatalf("mysql len=%d, want %d", len(mysqlBytes), MySQLPointSize)
		}
		if !bytes.Equal(stored[1:], mysqlBytes) {
			t.Fatalf("Decision 76 invariant violated: stored[1:] != bare/mysql bytes")
		}
		gotM, err := DecodeMySQLPoint(mysqlBytes)
		if err != nil {
			t.Fatalf("DecodeMySQLPoint: %v", err)
		}
		if gotM.SRID != p.SRID || math.Float64bits(gotM.X) != math.Float64bits(p.X) || math.Float64bits(gotM.Y) != math.Float64bits(p.Y) {
			t.Fatalf("mysql round-trip mismatch: got %+v, want %+v", gotM, p)
		}

		reStored, err := MySQLToStoredPoint(nil, mysqlBytes)
		if err != nil {
			t.Fatalf("MySQLToStoredPoint: %v", err)
		}
		if !bytes.Equal(reStored, stored) {
			t.Fatalf("MySQLToStoredPoint bytes mismatch")
		}

		plain, err := AppendWKBPoint(nil, p.X, p.Y)
		if err != nil {
			t.Fatalf("AppendWKBPoint: %v", err)
		}
		gx, gy, err := DecodeWKBPoint(plain)
		if err != nil {
			t.Fatalf("DecodeWKBPoint(LE): %v", err)
		}
		if math.Float64bits(gx) != math.Float64bits(p.X) || math.Float64bits(gy) != math.Float64bits(p.Y) {
			t.Fatalf("plain WKB LE mismatch")
		}

		// Big-endian plain WKB must also decode identically.
		var be [WKBPointSize]byte
		be[0] = ByteOrderBigEndian
		binary.BigEndian.PutUint32(be[1:5], TypePoint)
		binary.BigEndian.PutUint64(be[5:13], math.Float64bits(p.X))
		binary.BigEndian.PutUint64(be[13:21], math.Float64bits(p.Y))
		bx, by, err := DecodeWKBPoint(be[:])
		if err != nil {
			t.Fatalf("DecodeWKBPoint(BE): %v", err)
		}
		if math.Float64bits(bx) != math.Float64bits(p.X) || math.Float64bits(by) != math.Float64bits(p.Y) {
			t.Fatalf("plain WKB BE mismatch")
		}
	}
}

func TestPointErrors(t *testing.T) {
	if _, err := DecodeStoredPoint(nil); !errors.Is(err, ErrInvalid) {
		t.Fatalf("empty: got %v, want ErrInvalid", err)
	}
	badVer := make([]byte, StoredPointSize)
	badVer[0] = 0x02
	if _, err := DecodeStoredPoint(badVer); !errors.Is(err, ErrUnsupportedVersion) {
		t.Fatalf("bad version: got %v, want ErrUnsupportedVersion", err)
	}
	// Stored with EWKB SRID flag in the type word is rejected (SRID precedes WKB in v1).
	withSRIDFlag := make([]byte, StoredPointSize)
	withSRIDFlag[0] = Version1
	withSRIDFlag[5] = ByteOrderLittleEndian
	binary.LittleEndian.PutUint32(withSRIDFlag[6:10], TypePoint|FlagSRID)
	if _, err := DecodeStoredPoint(withSRIDFlag); !errors.Is(err, ErrInvalid) {
		t.Fatalf("stored with EWKB SRID flag: got %v, want ErrInvalid", err)
	}
	// Stored 3D Point Z rejected as ErrNotPoint (only 2D Point decoded here).
	pointZ := make([]byte, StoredPointSize)
	pointZ[0] = Version1
	pointZ[5] = ByteOrderLittleEndian
	binary.LittleEndian.PutUint32(pointZ[6:10], TypePoint|0x80000000)
	if _, err := DecodeStoredPoint(pointZ); !errors.Is(err, ErrNotPoint) {
		t.Fatalf("stored PointZ: got %v, want ErrNotPoint", err)
	}
	// Big-endian MySQL rejected
	beMySQL := make([]byte, MySQLPointSize)
	beMySQL[4] = ByteOrderBigEndian
	if _, err := DecodeMySQLPoint(beMySQL); !errors.Is(err, ErrBigEndianNotAllowed) {
		t.Fatalf("BE MySQL: got %v, want ErrBigEndianNotAllowed", err)
	}
	// NaN/Inf rejected on encode and decode
	if _, err := AppendStoredPoint(nil, Point{SRID: 4326, X: math.NaN(), Y: 0}); !errors.Is(err, ErrNonFiniteCoord) {
		t.Fatalf("NaN encode: got %v, want ErrNonFiniteCoord", err)
	}
	if _, err := AppendStoredPoint(nil, Point{SRID: 4326, X: 0, Y: math.Inf(1)}); !errors.Is(err, ErrNonFiniteCoord) {
		t.Fatalf("Inf encode: got %v, want ErrNonFiniteCoord", err)
	}
}

var sinkPt Point

func TestPointZeroAllocs(t *testing.T) {
	p := Point{SRID: 4326, X: 18.0686, Y: 59.3293}
	stored, _ := AppendStoredPoint(nil, p)
	mysqlBytes, _ := AppendMySQLPoint(nil, p)
	buf := make([]byte, 0, StoredPointSize)

	if a := testing.AllocsPerRun(500, func() {
		var err error
		sinkPt, err = DecodeStoredPoint(stored)
		if err != nil {
			t.Fatal(err)
		}
	}); a != 0 {
		t.Fatalf("DecodeStoredPoint allocs=%v, want 0", a)
	}
	if a := testing.AllocsPerRun(500, func() {
		var err error
		buf, err = AppendStoredPoint(buf[:0], p)
		if err != nil {
			t.Fatal(err)
		}
	}); a != 0 {
		t.Fatalf("AppendStoredPoint allocs=%v, want 0", a)
	}
	if a := testing.AllocsPerRun(500, func() {
		var err error
		sinkPt, err = DecodeMySQLPoint(mysqlBytes)
		if err != nil {
			t.Fatal(err)
		}
	}); a != 0 {
		t.Fatalf("DecodeMySQLPoint allocs=%v, want 0", a)
	}
}
