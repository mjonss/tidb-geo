package ellipsoid

import "math"

// LengthAcc accumulates segment lengths using Neumaier compensated summation
// (two-word binary64, ~106-bit effective precision) with unfused IEEE 754
// arithmetic.
//
// Boost.Geometry's length algorithm (used by MySQL) promotes double coordinates
// to long double during accumulation (80-bit on Linux x86_64, 128-bit on Linux
// aarch64, 64-bit on macOS arm64). Neumaier summation keeps deterministic
// bit-identity across all CPUs, OSes, and languages while matching Boost.Geometry
// within 0-1 ULP even on mixed-scale paths where naive double summation loses
// precision.
type LengthAcc struct {
	sum  float64
	comp float64
}

// Add adds a non-negative segment distance d to the accumulator.
func (a *LengthAcc) Add(d float64) {
	if math.IsNaN(d) || math.IsNaN(a.sum) {
		a.sum = math.NaN()
		a.comp = 0.0
		return
	}
	if math.IsInf(d, 0) || math.IsInf(a.sum, 0) {
		a.sum = a.sum + d
		a.comp = 0.0
		return
	}
	t := a.sum + d
	if a.sum >= d {
		a.comp = a.comp + ((a.sum - t) + d)
	} else {
		a.comp = a.comp + ((d - t) + a.sum)
	}
	a.sum = t
}

// AddLineRad accumulates the ellipsoidal Andoyer length in meters of a polyline
// represented as interleaved radian coordinates [lon0, lat0, lon1, lat1, ...].
//
// If len(xy) is odd or p is invalid (NaN, A <= 0, or Inf), the accumulator
// becomes NaN. Polylines with fewer than 2 points contribute 0.
func (a *LengthAcc) AddLineRad(xy []float64, p Params) {
	if len(xy)%2 != 0 || math.IsNaN(p.A) || math.IsNaN(p.F) || p.A <= 0.0 || math.IsInf(p.A, 0) {
		a.sum = math.NaN()
		a.comp = 0.0
		return
	}
	if len(xy) < 4 {
		for _, v := range xy {
			if math.IsNaN(v) {
				a.sum = math.NaN()
				a.comp = 0.0
				return
			}
		}
		return
	}
	lon1 := xy[0]
	lat1 := xy[1]
	for i := 2; i < len(xy); i += 2 {
		lon2 := xy[i]
		lat2 := xy[i+1]
		d := AndoyerDistanceRad(lon1, lat1, lon2, lat2, p)
		a.Add(d)
		if math.IsNaN(a.sum) {
			return
		}
		lon1 = lon2
		lat1 = lat2
	}
}

// AddLineUnitDeg accumulates the ellipsoidal Andoyer length in meters of a
// polyline represented as interleaved angular coordinates [lon0, lat0, ...]
// converted to radians via coord * degToRad. Works for any geographic SRS
// (e.g., degrees on SRID 4326/4267/4269, grads on SRID 4807).
func (a *LengthAcc) AddLineUnitDeg(xy []float64, degToRad float64, p Params) {
	if len(xy)%2 != 0 || math.IsNaN(degToRad) || math.IsNaN(p.A) || math.IsNaN(p.F) || p.A <= 0.0 || math.IsInf(p.A, 0) {
		a.sum = math.NaN()
		a.comp = 0.0
		return
	}
	if len(xy) < 4 {
		for _, v := range xy {
			if math.IsNaN(v) {
				a.sum = math.NaN()
				a.comp = 0.0
				return
			}
		}
		return
	}
	lon1 := float64(xy[0] * degToRad)
	lat1 := float64(xy[1] * degToRad)
	for i := 2; i < len(xy); i += 2 {
		lon2 := float64(xy[i] * degToRad)
		lat2 := float64(xy[i+1] * degToRad)
		d := AndoyerDistanceRad(lon1, lat1, lon2, lat2, p)
		a.Add(d)
		if math.IsNaN(a.sum) {
			return
		}
		lon1 = lon2
		lat1 = lat2
	}
}

// Result returns the accumulated length in meters, canonicalizing -0.0 to +0.0.
func (a *LengthAcc) Result() float64 {
	if math.IsNaN(a.sum) {
		return math.NaN()
	}
	res := a.sum + a.comp
	if res <= 0.0 {
		return 0.0
	}
	return res
}

// AndoyerLengthRad computes the ellipsoidal length in meters of a polyline
// given as interleaved radian coordinates [lon0, lat0, lon1, lat1, ...] on
// reference ellipsoid p.
func AndoyerLengthRad(xy []float64, p Params) float64 {
	var acc LengthAcc
	acc.AddLineRad(xy, p)
	return acc.Result()
}

// AndoyerLengthUnitDeg computes the ellipsoidal length in meters of a polyline
// given as interleaved angular coordinates [lon0, lat0, ...] converted via
// coord * degToRad on reference ellipsoid p.
func AndoyerLengthUnitDeg(xy []float64, degToRad float64, p Params) float64 {
	var acc LengthAcc
	acc.AddLineUnitDeg(xy, degToRad, p)
	return acc.Result()
}

// AndoyerLengthDeg computes the ellipsoidal length in meters of a polyline
// given as interleaved degree coordinates [lon0, lat0, ...] using MySQL's
// EPSG:4326 degree unit (DegToRad4326) on reference ellipsoid p.
func AndoyerLengthDeg(xy []float64, p Params) float64 {
	return AndoyerLengthUnitDeg(xy, DegToRad4326, p)
}

// WGS84LengthDeg computes ST_Length on SRID 4326 (WGS 84) in meters for a
// polyline given as interleaved degree coordinates [lon0, lat0, ...].
func WGS84LengthDeg(xy []float64) float64 {
	return AndoyerLengthUnitDeg(xy, DegToRad4326, WGS84)
}
