// Package sphere implements deterministic, bit-identical spherical geometry
// measurements (ST_Distance_Sphere) backed by correctly rounded math (crmath)
// and unfused IEEE 754 binary64 arithmetic.
package sphere

import (
	"math"

	"github.com/mjonss/crmath"
)

const (
	// DefaultRadius is MySQL / TiDB's default mean Earth radius in meters
	// for ST_Distance_Sphere (6370986.0 m).
	DefaultRadius float64 = 0x1.84daa80000000p+22 // 6370986.0

	// DegToRad is the correctly rounded binary64 value of pi / 180.
	DegToRad float64 = 0x1.1df46a2529d39p-6
)

// DistanceRad computes the great-circle distance on a sphere of the given
// radius between (lon1, lat1) and (lon2, lat2) in radians using the Haversine
// formula with unfused IEEE 754 operations and correctly rounded trig.
//
// Returns NaN if any coordinate or radius is NaN, or if radius <= 0 or Inf.
// Identical finite points always return +0.0.
func DistanceRad(lon1, lat1, lon2, lat2, radius float64) float64 {
	if math.IsNaN(lon1) || math.IsNaN(lat1) || math.IsNaN(lon2) || math.IsNaN(lat2) || math.IsNaN(radius) {
		return math.NaN()
	}
	if radius <= 0.0 || math.IsInf(radius, 0) {
		return math.NaN()
	}
	if lon1 == lon2 && lat1 == lat2 {
		return 0.0
	}
	dLat := float64(float64(lat2-lat1) * 0.5)
	dLon := float64(float64(lon2-lon1) * 0.5)
	sinDLat := crmath.Sin(dLat)
	sinDLon := crmath.Sin(dLon)
	cosLat1 := crmath.Cos(lat1)
	cosLat2 := crmath.Cos(lat2)
	sinDLat2 := float64(sinDLat * sinDLat)
	sinDLon2 := float64(sinDLon * sinDLon)
	cosProd := float64(cosLat1 * cosLat2)
	a := sinDLat2 + float64(cosProd*sinDLon2)
	if a > 1.0 {
		a = 1.0
	} else if a <= 0.0 {
		return 0.0
	}
	d := float64(float64(2.0*radius) * crmath.Asin(math.Sqrt(a)))
	if d == 0.0 {
		return 0.0
	}
	return d
}

// DistanceDeg computes the spherical distance between two points given in
// degrees (longitude, latitude) on a sphere of the given radius.
func DistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, radius float64) float64 {
	return DistanceRad(
		float64(lon1Deg*DegToRad),
		float64(lat1Deg*DegToRad),
		float64(lon2Deg*DegToRad),
		float64(lat2Deg*DegToRad),
		radius,
	)
}

// DistanceDefaultDeg computes ST_Distance_Sphere using DefaultRadius (6370986.0 m).
func DistanceDefaultDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return DistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, DefaultRadius)
}
