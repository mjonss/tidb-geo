package tidbgeo_test

import (
	"bufio"
	"encoding/binary"
	"encoding/hex"
	"flag"
	"fmt"
	"hash/fnv"
	"math"
	"os"
	"strconv"
	"strings"
	"testing"

	"github.com/mjonss/tidb-geo/ellipsoid"
	"github.com/mjonss/tidb-geo/sphere"
	"github.com/mjonss/tidb-geo/wkb"
)

var updateGolden = flag.Bool("update-golden", false, "regenerate testdata golden files")

type splitMix64 struct {
	state uint64
}

func (r *splitMix64) next() uint64 {
	r.state += 0x9e3779b97f4a7c15
	z := r.state
	z = (z ^ (z >> 30)) * 0xbf58476d1ce4e5b9
	z = (z ^ (z >> 27)) * 0x94d049bb133111eb
	return z ^ (z >> 31)
}

// nextUnit returns a deterministic float64 in [0, 1) using exact bit scaling.
func (r *splitMix64) nextUnit() float64 {
	return float64(r.next()>>11) * 0x1p-53
}

func canonBits(x float64) uint64 {
	if math.IsNaN(x) {
		return 0x7ff8000000000000
	}
	return math.Float64bits(x)
}

// computeCrossLangHash evaluates 100,000 deterministic coordinate pairs across
// sphere SRID 0, sphere WGS84 (SRID 4326), Boost Andoyer WGS84, spherical
// azimuth, 10,000 multi-vertex polylines for WGS84 ST_Length, and WKB
// stored/MySQL round-trips. Both Go and Rust must produce identical hashes.
func computeCrossLangHash() (hSph0, hSph4326, hAndoyer, hAzimuth, hLength, hWKB uint64) {
	hs0 := fnv.New64a()
	hs4 := fnv.New64a()
	ha := fnv.New64a()
	hz := fnv.New64a()
	hl := fnv.New64a()
	hw := fnv.New64a()
	var b8 [8]byte
	var buf [wkb.StoredPointSize]byte
	var lineBuf [20]float64

	rng := splitMix64{state: 0x2026112971db6e00}
	const N = 100000
	for i := 0; i < N; i++ {
		lon1 := (rng.nextUnit()*2.0 - 1.0) * 180.0
		lat1 := (rng.nextUnit()*2.0 - 1.0) * 90.0
		lon2 := (rng.nextUnit()*2.0 - 1.0) * 180.0
		lat2 := (rng.nextUnit()*2.0 - 1.0) * 90.0

		dSph0 := sphere.DistanceSRID0DefaultDeg(lon1, lat1, lon2, lat2)
		binary.LittleEndian.PutUint64(b8[:], canonBits(dSph0))
		hs0.Write(b8[:])

		dSph4 := sphere.DistanceWGS84Deg(lon1, lat1, lon2, lat2)
		binary.LittleEndian.PutUint64(b8[:], canonBits(dSph4))
		hs4.Write(b8[:])

		dAnd := ellipsoid.WGS84DistanceDeg(lon1, lat1, lon2, lat2)
		binary.LittleEndian.PutUint64(b8[:], canonBits(dAnd))
		ha.Write(b8[:])

		az := ellipsoid.AzimuthDeg(lon1, lat1, lon2, lat2)
		binary.LittleEndian.PutUint64(b8[:], canonBits(az))
		hz.Write(b8[:])

		if i < 10000 {
			nPts := 2 + (i % 9) // 2..10 vertices
			for j := 0; j < nPts; j++ {
				lineBuf[2*j] = (rng.nextUnit()*2.0 - 1.0) * 180.0
				lineBuf[2*j+1] = (rng.nextUnit()*2.0 - 1.0) * 90.0
			}
			dLen := ellipsoid.WGS84LengthDeg(lineBuf[:2*nPts])
			binary.LittleEndian.PutUint64(b8[:], canonBits(dLen))
			hl.Write(b8[:])
		}

		if i < 2000 {
			st, err := wkb.AppendStoredPoint(buf[:0], wkb.Point{SRID: 4326, X: lon1, Y: lat1})
			if err != nil {
				panic(err)
			}
			hw.Write(st)
		}
	}
	return hs0.Sum64(), hs4.Sum64(), ha.Sum64(), hz.Sum64(), hl.Sum64(), hw.Sum64()
}

type geoCase struct {
	label                  string
	lon1, lat1, lon2, lat2 float64
}

var curatedGeoCases = []geoCase{
	{"identical_origin", 0.0, 0.0, 0.0, 0.0},
	{"identical_stockholm", 18.0686, 59.3293, 18.0686, 59.3293},
	{"stockholm_to_sf", 18.0686, 59.3293, -122.4194, 37.7749},
	{"nyc_to_london", -74.0060, 40.7128, -0.1278, 51.5074},
	{"tokyo_to_sydney", 139.6917, 35.6895, 151.2093, -33.8688},
	{"equator_1deg", 0.0, 0.0, 1.0, 0.0},
	{"meridian_1deg", 0.0, 0.0, 0.0, 1.0},
	{"dateline_cross", 179.9999, 10.0, -179.9999, 10.0},
	{"antipodal_equator", 0.0, 0.0, 180.0, 0.0},
	{"antipodal_poles", 0.0, 90.0, 0.0, -90.0},
	{"near_antipodal", 0.0, 45.0, 180.0, -44.999999},
	{"near_north_pole", 10.0, 89.9999, -170.0, 89.9999},
	{"tiny_sep_1e-9", 18.0, 59.0, 18.0 + 1e-9, 59.0 + 1e-9},
	{"tiny_sep_1e-13", 18.0, 59.0, 18.0 + 1e-13, 59.0},
	{"near_1ulp_large_lon", -122.4194, 37.7749, math.Nextafter(-122.4194, 180.0), math.Nextafter(37.7749, 90.0)},
	{"due_north", 10.0, 20.0, 10.0, 30.0},
	{"due_south", 10.0, 30.0, 10.0, 20.0},
	{"due_east_eq", 10.0, 0.0, 20.0, 0.0},
	{"due_west_eq", 20.0, 0.0, 10.0, 0.0},
	{"neg_zero_coords", math.Copysign(0, -1), math.Copysign(0, -1), 0.0, 0.0},
}

func TestPinnedConstants(t *testing.T) {
	p := ellipsoid.NewParams(6378137.0, 298.257223563)
	if math.Float64bits(p.A) != math.Float64bits(ellipsoid.WGS84.A) {
		t.Fatalf("WGS84.A mismatch: got %016x, want %016x", math.Float64bits(p.A), math.Float64bits(ellipsoid.WGS84.A))
	}
	if math.Float64bits(p.B) != math.Float64bits(ellipsoid.WGS84.B) {
		t.Fatalf("WGS84.B mismatch: got %016x, want %016x", math.Float64bits(p.B), math.Float64bits(ellipsoid.WGS84.B))
	}
	if math.Float64bits(p.F) != math.Float64bits(ellipsoid.WGS84.F) {
		t.Fatalf("WGS84.F mismatch: got %016x, want %016x", math.Float64bits(p.F), math.Float64bits(ellipsoid.WGS84.F))
	}
	mr := sphere.MeanRadius(ellipsoid.WGS84.A, ellipsoid.WGS84.B)
	if math.Float64bits(mr) != math.Float64bits(sphere.DefaultRadiusWGS84) {
		t.Fatalf("DefaultRadiusWGS84 mismatch: got %016x, want %016x", math.Float64bits(mr), math.Float64bits(sphere.DefaultRadiusWGS84))
	}
}

func TestGoldenGeoAndCrossLangHash(t *testing.T) {
	const geoPath = "testdata/golden_geo.tsv"
	const hashPath = "testdata/golden_hashes.tsv"
	const wkbPath = "testdata/golden_wkb.tsv"

	if *updateGolden {
		if err := os.MkdirAll("testdata", 0o755); err != nil {
			t.Fatal(err)
		}
		var sb strings.Builder
		sb.WriteString("# label\tlon1_bits\tlat1_bits\tlon2_bits\tlat2_bits\tsphere_srid0_bits\tsphere_wgs84_bits\tandoyer_bits\tazimuth_bits\n")
		for _, tc := range curatedGeoCases {
			ds0 := sphere.DistanceSRID0DefaultDeg(tc.lon1, tc.lat1, tc.lon2, tc.lat2)
			ds4 := sphere.DistanceWGS84Deg(tc.lon1, tc.lat1, tc.lon2, tc.lat2)
			da := ellipsoid.WGS84DistanceDeg(tc.lon1, tc.lat1, tc.lon2, tc.lat2)
			az := ellipsoid.AzimuthDeg(tc.lon1, tc.lat1, tc.lon2, tc.lat2)
			fmt.Fprintf(&sb, "%s\t%016x\t%016x\t%016x\t%016x\t%016x\t%016x\t%016x\t%016x\n",
				tc.label,
				math.Float64bits(tc.lon1), math.Float64bits(tc.lat1),
				math.Float64bits(tc.lon2), math.Float64bits(tc.lat2),
				canonBits(ds0), canonBits(ds4), canonBits(da), canonBits(az))
		}
		if err := os.WriteFile(geoPath, []byte(sb.String()), 0o644); err != nil {
			t.Fatal(err)
		}

		hs0, hs4, ha, hz, hl, hw := computeCrossLangHash()
		hContent := fmt.Sprintf("# name\tfnv1a_64_hex\nsphere_srid0_100k\t%016x\nsphere_wgs84_100k\t%016x\nandoyer_100k\t%016x\nazimuth_100k\t%016x\nlength_10k\t%016x\nwkb_2k\t%016x\n",
			hs0, hs4, ha, hz, hl, hw)
		if err := os.WriteFile(hashPath, []byte(hContent), 0o644); err != nil {
			t.Fatal(err)
		}

		var wb strings.Builder
		wb.WriteString("# label\tsrid\tx_bits\ty_bits\tstored_hex\tmysql_hex\twkb_le_hex\n")
		wkbPts := []struct {
			label string
			p     wkb.Point
		}{
			{"origin_0", wkb.Point{SRID: 0, X: 0, Y: 0}},
			{"stockholm_4326", wkb.Point{SRID: 4326, X: 18.0686, Y: 59.3293}},
			{"sf_4326", wkb.Point{SRID: 4326, X: -122.4194, Y: 37.7749}},
			{"neg_zero_3857", wkb.Point{SRID: 3857, X: math.Copysign(0, -1), Y: -1.5}},
		}
		for _, tc := range wkbPts {
			st, _ := wkb.AppendStoredPoint(nil, tc.p)
			my, _ := wkb.AppendMySQLPoint(nil, tc.p)
			pl, _ := wkb.AppendWKBPoint(nil, tc.p.X, tc.p.Y)
			fmt.Fprintf(&wb, "%s\t%d\t%016x\t%016x\t%s\t%s\t%s\n",
				tc.label, tc.p.SRID, math.Float64bits(tc.p.X), math.Float64bits(tc.p.Y),
				hex.EncodeToString(st), hex.EncodeToString(my), hex.EncodeToString(pl))
		}
		if err := os.WriteFile(wkbPath, []byte(wb.String()), 0o644); err != nil {
			t.Fatal(err)
		}
		t.Logf("updated golden files: sph0=%016x sph4326=%016x andoyer=%016x azimuth=%016x length=%016x wkb=%016x", hs0, hs4, ha, hz, hl, hw)
	}

	// Verify golden_geo.tsv
	f, err := os.Open(geoPath)
	if err != nil {
		t.Fatalf("open %s: %v", geoPath, err)
	}
	defer f.Close()
	sc := bufio.NewScanner(f)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		cols := strings.Split(line, "\t")
		if len(cols) != 9 {
			t.Fatalf("bad row: %q", line)
		}
		parseHex := func(s string) uint64 {
			v, err := strconv.ParseUint(s, 16, 64)
			if err != nil {
				t.Fatalf("parse %q: %v", s, err)
			}
			return v
		}
		lon1 := math.Float64frombits(parseHex(cols[1]))
		lat1 := math.Float64frombits(parseHex(cols[2]))
		lon2 := math.Float64frombits(parseHex(cols[3]))
		lat2 := math.Float64frombits(parseHex(cols[4]))
		wantSph0 := parseHex(cols[5])
		wantSph4 := parseHex(cols[6])
		wantAnd := parseHex(cols[7])
		wantAz := parseHex(cols[8])

		gotSph0 := canonBits(sphere.DistanceSRID0DefaultDeg(lon1, lat1, lon2, lat2))
		gotSph4 := canonBits(sphere.DistanceWGS84Deg(lon1, lat1, lon2, lat2))
		gotAnd := canonBits(ellipsoid.WGS84DistanceDeg(lon1, lat1, lon2, lat2))
		gotAz := canonBits(ellipsoid.AzimuthDeg(lon1, lat1, lon2, lat2))

		if gotSph0 != wantSph0 {
			t.Errorf("%s sphere_srid0: got %016x, want %016x", cols[0], gotSph0, wantSph0)
		}
		if gotSph4 != wantSph4 {
			t.Errorf("%s sphere_wgs84: got %016x, want %016x", cols[0], gotSph4, wantSph4)
		}
		if gotAnd != wantAnd {
			t.Errorf("%s andoyer: got %016x, want %016x", cols[0], gotAnd, wantAnd)
		}
		if gotAz != wantAz {
			t.Errorf("%s azimuth: got %016x, want %016x", cols[0], gotAz, wantAz)
		}
	}

	// Verify golden_hashes.tsv
	hf, err := os.Open(hashPath)
	if err != nil {
		t.Fatalf("open %s: %v", hashPath, err)
	}
	defer hf.Close()
	wantHashes := make(map[string]uint64)
	hsc := bufio.NewScanner(hf)
	for hsc.Scan() {
		line := strings.TrimSpace(hsc.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		cols := strings.Split(line, "\t")
		v, err := strconv.ParseUint(cols[1], 16, 64)
		if err != nil {
			t.Fatal(err)
		}
		wantHashes[cols[0]] = v
	}
	hs0, hs4, ha, hz, hl, hw := computeCrossLangHash()
	if hs0 != wantHashes["sphere_srid0_100k"] {
		t.Errorf("sphere_srid0_100k hash: got %016x, want %016x", hs0, wantHashes["sphere_srid0_100k"])
	}
	if hs4 != wantHashes["sphere_wgs84_100k"] {
		t.Errorf("sphere_wgs84_100k hash: got %016x, want %016x", hs4, wantHashes["sphere_wgs84_100k"])
	}
	if ha != wantHashes["andoyer_100k"] {
		t.Errorf("andoyer_100k hash: got %016x, want %016x", ha, wantHashes["andoyer_100k"])
	}
	if hz != wantHashes["azimuth_100k"] {
		t.Errorf("azimuth_100k hash: got %016x, want %016x", hz, wantHashes["azimuth_100k"])
	}
	if hl != wantHashes["length_10k"] {
		t.Errorf("length_10k hash: got %016x, want %016x", hl, wantHashes["length_10k"])
	}
	if hw != wantHashes["wkb_2k"] {
		t.Errorf("wkb_2k hash: got %016x, want %016x", hw, wantHashes["wkb_2k"])
	}
}

var geoAllocSink float64

func TestGeoZeroAllocs(t *testing.T) {
	if a := testing.AllocsPerRun(500, func() {
		geoAllocSink = sphere.DistanceSRID0DefaultDeg(18.0686, 59.3293, -122.4194, 37.7749)
	}); a != 0 {
		t.Errorf("sphere.DistanceSRID0DefaultDeg allocs=%v, want 0", a)
	}
	if a := testing.AllocsPerRun(500, func() {
		geoAllocSink = sphere.DistanceWGS84Deg(18.0686, 59.3293, -122.4194, 37.7749)
	}); a != 0 {
		t.Errorf("sphere.DistanceWGS84Deg allocs=%v, want 0", a)
	}
	if a := testing.AllocsPerRun(500, func() {
		geoAllocSink = ellipsoid.WGS84DistanceDeg(18.0686, 59.3293, -122.4194, 37.7749)
	}); a != 0 {
		t.Errorf("ellipsoid.WGS84DistanceDeg allocs=%v, want 0", a)
	}
	if a := testing.AllocsPerRun(500, func() {
		geoAllocSink = ellipsoid.AzimuthDeg(18.0686, 59.3293, -122.4194, 37.7749)
	}); a != 0 {
		t.Errorf("ellipsoid.AzimuthDeg allocs=%v, want 0", a)
	}
}
