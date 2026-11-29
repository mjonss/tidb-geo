//! Deterministic, bit-identical geospatial kernels for TiDB and TiKV.
//!
//! All transcendental operations use correctly rounded (0.5 ULP RN) functions
//! from CORE-MATH commit `b464d7d` (`crmath-core`), matching Go
//! `github.com/mjonss/crmath`, and all composite formulas follow the exact
//! unfused IEEE 754 binary64 evaluation order specified in `../spec/SPEC.md`
//! to guarantee 0 differing bits against the companion Go implementation.

pub mod ellipsoid;
pub mod sphere;
pub mod wkb;
