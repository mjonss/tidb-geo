// Package ellipsoid implements deterministic, bit-identical ellipsoidal
// distance (Andoyer's formula) and forward azimuth kernels backed by correctly
// rounded math (crmath) and unfused IEEE 754 binary64 arithmetic.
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
	// DegToRad is the correctly rounded binary64 value of pi / 180.
	DegToRad float64 = 0x1.1df46a2529d39p-6
)

// Params defines an oblate reference ellipsoid by semi-major axis A (meters)
// and flattening F = 1 / InvF.
type Params struct {
	A float64
	F float64
}

// WGS84 is the WGS 84 reference ellipsoid (EPSG:4326):
// semi-major axis A = 6378137.0 m, flattening F = 1 / 298.257223563.
var WGS84 = Params{
	A: 0x1.854a640000000p+22, // 6378137.0
	F: 0x1.b775a84f3e128p-9,  // 1.0 / 298.257223563
}

// AndoyerDistanceRad computes the ellipsoidal surface distance in meters
// between (lon1, lat1) and (lon2, lat2) in radians using Andoyer's formula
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

	fMid := float64(float64(lat1+lat2) * 0.5)
	gHalf := float64(float64(lat1-lat2) * 0.5)
	lHalf := float64(float64(lon1-lon2) * 0.5)

	sinF, cosF := crmath.Sincos(fMid)
	sinG, cosG := crmath.Sincos(gHalf)
	sinL, cosL := crmath.Sincos(lHalf)

	sinG2 := float64(sinG * sinG)
	cosG2 := float64(cosG * cosG)
	sinF2 := float64(sinF * sinF)
	cosF2 := float64(cosF * cosF)
	sinL2 := float64(sinL * sinL)
	cosL2 := float64(cosL * cosL)

	s := float64(sinG2*cosL2) + float64(cosF2*sinL2)
	c := float64(cosG2*cosL2) + float64(sinF2*sinL2)
	if s == 0.0 {
		return 0.0
	}
	if c == 0.0 {
		return float64(Pi * p.A)
	}

	omega := crmath.Atan(math.Sqrt(s / c))
	if omega == 0.0 {
		return 0.0
	}
	r := math.Sqrt(float64(s*c)) / omega
	d := float64(float64(2.0*omega) * p.A)
	h1 := float64(float64(3.0*r)-1.0) / float64(2.0*c)
	h2 := float64(float64(3.0*r)+1.0) / float64(2.0*s)
	term1 := float64(h1 * float64(sinF2*cosG2))
	term2 := float64(h2 * float64(cosF2*sinG2))
	corr := 1.0 + float64(p.F*float64(term1-term2))
	res := float64(d * corr)
	if res <= 0.0 {
		return 0.0
	}
	return res
}

// AndoyerDistanceDeg computes Andoyer ellipsoidal distance for coordinates in
// degrees (longitude, latitude).
func AndoyerDistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64, p Params) float64 {
	return AndoyerDistanceRad(
		float64(lon1Deg*DegToRad),
		float64(lat1Deg*DegToRad),
		float64(lon2Deg*DegToRad),
		float64(lat2Deg*DegToRad),
		p,
	)
}

// WGS84DistanceDeg computes Andoyer distance on the WGS 84 ellipsoid for
// degree coordinates (longitude, latitude).
func WGS84DistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return AndoyerDistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, WGS84)
}

// AzimuthRad computes the initial forward azimuth in radians in [0, 2*pi) from
// (lon1, lat1) to (lon2, lat2) (all in radians), measured clockwise from north.
// Returns NaN for identical points or NaN inputs.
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

// AzimuthDeg computes the initial forward azimuth in radians in [0, 2*pi) for
// degree coordinates (longitude, latitude).
func AzimuthDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return AzimuthRad(
		float64(lon1Deg*DegToRad),
		float64(lat1Deg*DegToRad),
		float64(lon2Deg*DegToRad),
		float64(lat2Deg*DegToRad),
	)
}
