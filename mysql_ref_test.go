package tidbgeo_test

import (
	"bufio"
	"math"
	"os"
	"strconv"
	"strings"
	"testing"

	"github.com/mjonss/tidb-geo/ellipsoid"
	"github.com/mjonss/tidb-geo/sphere"
)

func ulpDiff(a, b float64) uint64 {
	if math.IsNaN(a) && math.IsNaN(b) {
		return 0
	}
	if a == 0 && b == 0 {
		return 0
	}
	ua := math.Float64bits(a)
	ub := math.Float64bits(b)
	if (ua>>63) != (ub>>63) {
		return math.MaxUint64
	}
	if ua > ub {
		return ua - ub
	}
	return ub - ua
}

func parseHexFloat(t *testing.T, s string) float64 {
	t.Helper()
	v, err := strconv.ParseUint(s, 16, 64)
	if err != nil {
		t.Fatalf("parse hex float %q: %v", s, err)
	}
	return math.Float64frombits(v)
}

func parseCoordsHex(t *testing.T, s string) []float64 {
	t.Helper()
	parts := strings.Split(s, ",")
	out := make([]float64, len(parts))
	for i, p := range parts {
		out[i] = parseHexFloat(t, p)
	}
	return out
}

// TestMySQL97ReferenceVectors verifies tidb-geo directly against reference
// outputs measured from MySQL 9.7.2 (testdata/mysql_9_7_reference.tsv).
//
// Because tidb-geo uses correctly rounded CORE-MATH trig while MySQL uses
// host glibc libm, a 0-1 ULP difference on trig-dominated outputs is expected
// on a tiny fraction of cases.
func TestMySQL97ReferenceVectors(t *testing.T) {
	f, err := os.Open("testdata/mysql_9_7_reference.tsv")
	if err != nil {
		t.Fatalf("open mysql reference vectors: %v", err)
	}
	defer f.Close()

	var total, bitExact int
	var maxULP uint64

	sc := bufio.NewScanner(f)
	sc.Buffer(make([]byte, 0, 64*1024), 1024*1024)
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if line == "" || strings.HasPrefix(line, "#") {
			continue
		}
		cols := strings.Split(line, "\t")
		if len(cols) != 10 {
			t.Fatalf("expected 10 columns, got %d: %q", len(cols), line)
		}
		kind := cols[0]
		label := cols[1]
		a := parseHexFloat(t, cols[3])
		invF := parseHexFloat(t, cols[4])
		unit := parseHexFloat(t, cols[5])
		radius := parseHexFloat(t, cols[6])
		want := parseHexFloat(t, cols[8])

		var got float64
		switch kind {
		case "sphere_srid0":
			xy := parseCoordsHex(t, cols[7])
			got = sphere.DistanceSRID0Deg(xy[0], xy[1], xy[2], xy[3], radius)
		case "sphere_4326":
			xy := parseCoordsHex(t, cols[7])
			got = sphere.DistanceWGS84Deg(xy[0], xy[1], xy[2], xy[3])
		case "andoyer_dist":
			xy := parseCoordsHex(t, cols[7])
			p := ellipsoid.NewParams(a, invF)
			got = ellipsoid.AndoyerDistanceUnitDeg(xy[0], xy[1], xy[2], xy[3], unit, p)
		case "andoyer_len":
			xy := parseCoordsHex(t, cols[7])
			p := ellipsoid.NewParams(a, invF)
			got = ellipsoid.AndoyerLengthUnitDeg(xy, unit, p)
		case "andoyer_mlen":
			p := ellipsoid.NewParams(a, invF)
			var acc ellipsoid.LengthAcc
			for _, part := range strings.Split(cols[7], "|") {
				xy := parseCoordsHex(t, part)
				acc.AddLineUnitDeg(xy, unit, p)
			}
			got = acc.Result()
		default:
			t.Fatalf("unknown kind %q", kind)
		}

		u := ulpDiff(got, want)
		total++
		if u == 0 {
			bitExact++
		}
		if u > maxULP {
			maxULP = u
		}
		if kind == "sphere_srid0" || kind == "sphere_4326" {
			if u > 2 {
				t.Errorf("%s/%s: got=%016x (%.17g), mysql=%016x (%.17g), ulp_diff=%d",
					kind, label, math.Float64bits(got), got, math.Float64bits(want), want, u)
			}
		} else {
			// Boost's acos Andoyer amplifies 1 ULP from glibc trig on ~1m segments
			// and uses a separate meridian path for exact dlon == 0; check relative error <= 1e-9.
			rel := 0.0
			if want != 0 {
				rel = math.Abs(got-want) / math.Abs(want)
			} else if got != 0 {
				rel = math.Inf(1)
			}
			if u > 2 && rel > 1e-9 {
				t.Errorf("%s/%s: got=%016x (%.17g), mysql=%016x (%.17g), rel=%.3e, ulp_diff=%d",
					kind, label, math.Float64bits(got), got, math.Float64bits(want), want, rel, u)
			}
		}
	}
	if err := sc.Err(); err != nil {
		t.Fatal(err)
	}
	if total < 70 {
		t.Fatalf("expected >= 70 MySQL reference vectors, got %d", total)
	}
	if bitExact*10 < total*9 {
		t.Errorf("expected >= 90%% bit-identical with MySQL 9.7.2, got %d/%d", bitExact, total)
	}
	t.Logf("MySQL 9.7.2 reference vectors: %d/%d bit-identical (%.1f%%), max ULP diff = %d",
		bitExact, total, 100.0*float64(bitExact)/float64(total), maxULP)
}

func TestLengthEdgeCasesAndZeroAllocs(t *testing.T) {
	if got := ellipsoid.WGS84LengthDeg(nil); got != 0.0 || math.Signbit(got) {
		t.Errorf("nil polyline: got %v, want +0.0", got)
	}
	if got := ellipsoid.WGS84LengthDeg([]float64{18.0, 59.0}); got != 0.0 || math.Signbit(got) {
		t.Errorf("1-point polyline: got %v, want +0.0", got)
	}
	if got := ellipsoid.WGS84LengthDeg([]float64{18.0, 59.0, 19.0}); !math.IsNaN(got) {
		t.Errorf("odd-length slice: got %v, want NaN", got)
	}
	if got := ellipsoid.WGS84LengthDeg([]float64{math.NaN(), 59.0}); !math.IsNaN(got) {
		t.Errorf("1-point NaN: got %v, want NaN", got)
	}
	if got := ellipsoid.AndoyerLengthDeg([]float64{0, 0, 1, 1}, ellipsoid.Params{A: -1, F: 0}); !math.IsNaN(got) {
		t.Errorf("invalid ellipsoid A <= 0: got %v, want NaN", got)
	}

	line := []float64{18.0686, 59.3293, -122.4194, 37.7749, -0.1278, 51.5074}
	if a := testing.AllocsPerRun(500, func() {
		geoAllocSink = ellipsoid.WGS84LengthDeg(line)
	}); a != 0 {
		t.Errorf("ellipsoid.WGS84LengthDeg allocs=%v, want 0", a)
	}
}
