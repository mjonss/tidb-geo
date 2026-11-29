// Package sphere implements deterministic, bit-identical spherical geometry
// measurements (ST_Distance_Sphere) backed by correctly rounded math (crmath)
// and unfused IEEE 754 binary64 arithmetic.
package sphere

import (
	"math"

	"github.com/mjonss/crmath"
)

const (
	// Pi is the correctly rounded binary64 value of pi.
	Pi float64 = 0x1.921fb54442d18p+1

	// DefaultRadiusSRID0 is MySQL's default Earth radius in meters for
	// ST_Distance_Sphere on SRID 0 (6370986.0 m).
	DefaultRadiusSRID0 float64 = 0x1.84daa80000000p+22 // 6370986.0

	// DefaultRadius is an alias for DefaultRadiusSRID0 (6370986.0 m).
	DefaultRadius float64 = DefaultRadiusSRID0

	// DefaultRadiusWGS84 is the WGS 84 mean radius (2*a + b) / 3 in meters
	// (6371008.771415059 m), matching MySQL's default ST_Distance_Sphere radius
	// for SRID 4326.
	DefaultRadiusWGS84 float64 = 0x1.84db0315edd45p+22 // 6371008.771415059

	// DegToRad4326 is MySQL's EPSG:4326 angular unit conversion factor
	// (UNIT["degree", 0.017453292519943278]).
	DegToRad4326 float64 = 0x1.1df46a2529d34p-6
)

// DegToRadSRID0 converts degrees to radians using MySQL's SRID 0 formula
// (deg * Pi) / 180.0.
func DegToRadSRID0(deg float64) float64 {
	return float64(deg*Pi) / 180.0
}

// MeanRadius returns the mean spherical radius (2*a + b) / 3 for an ellipsoid
// with semi-major axis a and semi-minor axis b, matching MySQL's default
// geographic ST_Distance_Sphere radius.
func MeanRadius(a, b float64) float64 {
	return (float64(2.0*a) + b) / 3.0
}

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

// DistanceSRID0Deg computes ST_Distance_Sphere for SRID 0 degree coordinates
// (longitude, latitude) using MySQL's (deg * Pi) / 180.0 conversion and the
// specified sphere radius in meters.
func DistanceSRID0Deg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, radius float64) float64 {
	return DistanceRad(
		DegToRadSRID0(lon1Deg),
		DegToRadSRID0(lat1Deg),
		DegToRadSRID0(lon2Deg),
		DegToRadSRID0(lat2Deg),
		radius,
	)
}

// DistanceSRID0DefaultDeg computes ST_Distance_Sphere on SRID 0 using
// DefaultRadiusSRID0 (6370986.0 m).
func DistanceSRID0DefaultDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return DistanceSRID0Deg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, DefaultRadiusSRID0)
}

// DistanceDeg is an alias for DistanceSRID0Deg.
func DistanceDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, radius float64) float64 {
	return DistanceSRID0Deg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, radius)
}

// DistanceDefaultDeg is an alias for DistanceSRID0DefaultDeg.
func DistanceDefaultDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return DistanceSRID0DefaultDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg)
}

// DistanceGeoDeg computes ST_Distance_Sphere for geographic SRS degree
// coordinates (longitude, latitude) using the SRS angular unit factor degToRad
// and sphere radius in meters.
func DistanceGeoDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, degToRad, radius float64) float64 {
	return DistanceRad(
		float64(lon1Deg*degToRad),
		float64(lat1Deg*degToRad),
		float64(lon2Deg*degToRad),
		float64(lat2Deg*degToRad),
		radius,
	)
}

// DistanceWGS84Deg computes ST_Distance_Sphere on SRID 4326 (WGS 84) using
// MySQL's EPSG:4326 degree unit (DegToRad4326) and WGS 84 mean radius
// (DefaultRadiusWGS84 = 6371008.771415059 m).
func DistanceWGS84Deg(lon1Deg, lat1Deg, lon2Deg, lat2Deg float64) float64 {
	return DistanceGeoDeg(lon1Deg, lat1Deg, lon2Deg, lat2Deg, DegToRad4326, DefaultRadiusWGS84)
}
