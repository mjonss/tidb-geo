// Package ellipsoid implements deterministic, bit-identical ellipsoidal
// distance (Boost.Geometry / MySQL Andoyer formulation) and spherical forward
// azimuth kernels backed by correctly rounded math (crmath) and unfused
// IEEE 754 binary64 arithmetic.
package ellipsoid

import (
	"math"

	"github.com/mjonss/crmath"
)

const (
	// Pi is the correctly rounded binary64 value of pi.
	Pi float64 = 0x1.921fb54442d18p+1
	// TwoPi is the correctly rounded binary64 value of 2*pi.
	TwoPi float64 = 0x1.921fb54442d18p+2
	// DegToRad4326 is MySQL's EPSG:4326 angular unit conversion factor
	// (UNIT["degree", 0.017453292519943278]).
	DegToRad4326 float64 = 0x1.1df46a2529d34p-6
)

// Params defines an oblate reference ellipsoid by semi-major axis A (meters),
// semi-minor axis B (meters), and flattening F = (A - B) / A (matching
// Boost.Geometry's formula::flattening).
type Params struct {
	A float64
	B float64
	F float64
}

// NewParams constructs ellipsoid Params from semi-major axis a (meters) and
// inverse flattening invF using Boost.Geometry / MySQL's exact formulas:
// b = a * (1 - 1/invF) and f = (a - b) / a.
func NewParams(a, invF float64) Params {
	b := float64(a * (1.0 - 1.0/invF))
	f := (a - b) / a
	return Params{A: a, B: b, F: f}
}

// WGS84 is the WGS 84 reference ellipsoid (EPSG:4326) with Boost.Geometry /
// MySQL's exact derived B and F = (A - B) / A:
// A = 6378137.0 m, B = 6356752.314245179 m, F = 0.0033528106647475126.
var WGS84 = Params{
	A: 0x1.854a640000000p+22,
	B: 0x1.83fc4141c97d0p+22,
	F: 0x1.b775a84f3e172p-9,
}

// AndoyerDistanceRad computes the ellipsoidal surface distance in meters
// between (lon1, lat1) and (lon2, lat2) in radians using Boost.Geometry 1.77's
// acos Andoyer formulation (as used by MySQL ST_Distance on geographic SRS)
// with unfused IEEE 754 arithmetic and correctly rounded trig.
func AndoyerDistanceRad(lon1, lat1, lon2, lat2 float64, p Params) float64 {
	if math.IsNaN(lon1) || math.IsNaN(lat1) || math.IsNaN(lon2) || math.IsNaN(lat2) ||
		math.IsNaN(p.A) || math.IsNaN(p.F) {
		return math.NaN()
	}
	if p.A <= 0.0 || math.IsInf(p.A, 0) {
		return math.NaN()
	}
	if lon1 == lon2 && lat1 == lat2 {
		return 0.0
	}

	dLon := lon2 - lon1
	cosDLon := crmath.Cos(dLon)
	sinLat1, cosLat1 := crmath.Sincos(lat1)
	sinLat2, cosLat2 := crmath.Sincos(lat2)

	cosD := float64(sinLat1*sinLat2) + float64(float64(cosLat1*cosLat2)*cosDLon)
	if cosD < -1.0 {
		cosD = -1.0
	} else if cosD > 1.0 {
		cosD = 1.0
	}

	d := crmath.Acos(cosD)
	sinD := crmath.Sin(d)

	kDiff := sinLat1 - sinLat2
	k := float64(kDiff * kDiff)
	lSum := sinLat1 + sinLat2
	l := float64(lSum * lSum)
	threeSinD := float64(3.0 * sinD)

	oneMinusCosD := 1.0 - cosD
	onePlusCosD := 1.0 + cosD

	// Boost.Geometry uses math::equals(x, 0) with machine epsilon (2^-52).
	// Using == 0.0 instead lets 1 + cosD = 2^-52 near antipodes blow up G*L.
	const eps = 0x1p-52
	var h, g float64
	if oneMinusCosD > eps {
		h = (d + threeSinD) / oneMinusCosD
	}
	if onePlusCosD > eps {
		g = (d - threeSinD) / onePlusCosD
	}

	dd := float64(-(p.F / 4.0) * (float64(h*k) + float64(g*l)))
	res := float64(p.A * (d + dd))
	if res <= 0.0 {
		return 0.0
	}
	return res
}

// AndoyerDistanceUnitDeg computes Andoyer ellipsoidal distance for geographic
// degree coordinates (longitude, latitude) using the specified angular unit
// conversion factor degToRad.
func AndoyerDistanceUnitDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, degToRad float64, p Params) float64 {
	return AndoyerDistanceRad(
		float64(lon1Deg*degToRad),
		float64(lat1Deg*degToRad),
		float64(lon2Deg*degToRad),
		float64(lat2Deg*degToRad),
		p,
	)
}

// AndoyerDistanceDeg computes Andoyer ellipsoidal distance for degree
// coordinates (longitude, latitude) using MySQL's EPSG:4326 angular unit
// (DegToRad4326).
func AndoyerDistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64, p Params) float64 {
	return AndoyerDistanceUnitDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, DegToRad4326, p)
}

// WGS84DistanceDeg computes Andoyer distance on the WGS 84 ellipsoid for
// degree coordinates (longitude, latitude) using MySQL's EPSG:4326 degree unit.
func WGS84DistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return AndoyerDistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, WGS84)
}

// AzimuthRad computes the initial spherical forward azimuth in radians in
// [0, 2*pi) from (lon1, lat1) to (lon2, lat2) (all in radians), measured
// clockwise from north. Returns NaN for identical points or NaN inputs.
func AzimuthRad(lon1, lat1, lon2, lat2 float64) float64 {
	if math.IsNaN(lon1) || math.IsNaN(lat1) || math.IsNaN(lon2) || math.IsNaN(lat2) {
		return math.NaN()
	}
	if lon1 == lon2 && lat1 == lat2 {
		return math.NaN()
	}
	dLon := lon2 - lon1
	sinDLon, cosDLon := crmath.Sincos(dLon)
	sinLat1, cosLat1 := crmath.Sincos(lat1)
	sinLat2, cosLat2 := crmath.Sincos(lat2)

	y := float64(sinDLon * cosLat2)
	x := float64(cosLat1*sinLat2) - float64(float64(sinLat1*cosLat2)*cosDLon)
	if x == 0.0 && y == 0.0 {
		return math.NaN()
	}
	az := crmath.Atan2(y, x)
	if az < 0.0 {
		az = az + TwoPi
		if az >= TwoPi {
			az = 0.0
		}
	}
	if az == 0.0 {
		return 0.0
	}
	return az
}

// AzimuthDeg computes the initial spherical forward azimuth in radians in
// [0, 2*pi) for degree coordinates (longitude, latitude) using MySQL's
// EPSG:4326 angular unit (DegToRad4326).
func AzimuthDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return AzimuthRad(
		float64(lon1Deg*DegToRad4326),
		float64(lat1Deg*DegToRad4326),
		float64(lon2Deg*DegToRad4326),
		float64(lat2Deg*DegToRad4326),
	)
}
