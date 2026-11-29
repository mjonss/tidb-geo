/*
 * tidb_geo.h - C ABI for deterministic, bit-identical TiDB / TiKV / TiFlash
 * geospatial kernels and pinned CORE-MATH (commit b464d7d) elementary math.
 *
 * Licensed under the Apache License, Version 2.0.
 */

#ifndef TIDB_GEO_H
#define TIDB_GEO_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define TIDB_GEO_ABI_VERSION 1u

/* WKB error / status codes returned by tidb_geo_wkb_* functions. */
#define TIDB_GEO_OK                      0
#define TIDB_GEO_ERR_NULL_PTR           -1
#define TIDB_GEO_ERR_INVALID            -2
#define TIDB_GEO_ERR_UNSUPPORTED_VER    -3
#define TIDB_GEO_ERR_BIG_ENDIAN         -4
#define TIDB_GEO_ERR_NOT_POINT          -5
#define TIDB_GEO_ERR_NON_FINITE_COORD   -6

/* Fixed byte sizes for 2D Point codecs. */
#define TIDB_GEO_STORED_POINT_SIZE 26u
#define TIDB_GEO_MYSQL_POINT_SIZE  25u

/* Oblate reference ellipsoid: semi-major a, semi-minor b, flattening f = (a - b) / a. */
typedef struct tidb_geo_ellipsoid {
    double a;
    double b;
    double f;
} tidb_geo_ellipsoid_t;

/* Neumaier compensated length accumulator (~106-bit effective precision). */
typedef struct tidb_geo_length_acc {
    double sum;
    double comp;
} tidb_geo_length_acc_t;

/* 2D Point with SRID (longitude-first X = lon, Y = lat on geographic SRS). */
typedef struct tidb_geo_point {
    uint32_t srid;
    double x;
    double y;
} tidb_geo_point_t;

/* Returns TIDB_GEO_ABI_VERSION. */
uint32_t tidb_geo_abi_version(void);

/* --- Ellipsoid & sphere helpers --- */

/* Constructs ellipsoid params: b = a * (1 - 1/inv_f), f = (a - b) / a. */
tidb_geo_ellipsoid_t tidb_geo_ellipsoid_new(double a, double inv_f);

/* Returns the pinned WGS 84 (EPSG:4326) ellipsoid parameters. */
tidb_geo_ellipsoid_t tidb_geo_ellipsoid_wgs84(void);

/* Returns the mean spherical radius (2*a + b) / 3. */
double tidb_geo_sphere_mean_radius(double a, double b);

/* --- Spherical distance (ST_Distance_Sphere) --- */

double tidb_geo_sphere_distance_rad(double lon1, double lat1,
                                    double lon2, double lat2,
                                    double radius);

double tidb_geo_sphere_distance_srid0_deg(double lon1_deg, double lat1_deg,
                                          double lon2_deg, double lat2_deg,
                                          double radius);

double tidb_geo_sphere_distance_srid0_default_deg(double lon1_deg, double lat1_deg,
                                                  double lon2_deg, double lat2_deg);

double tidb_geo_sphere_distance_geo_deg(double lon1_deg, double lat1_deg,
                                        double lon2_deg, double lat2_deg,
                                        double deg_to_rad, double radius);

double tidb_geo_sphere_distance_wgs84_deg(double lon1_deg, double lat1_deg,
                                          double lon2_deg, double lat2_deg);

/* --- Ellipsoidal Andoyer distance, ST_Length, and spherical azimuth --- */

double tidb_geo_andoyer_distance_rad(double lon1, double lat1,
                                     double lon2, double lat2,
                                     tidb_geo_ellipsoid_t p);

double tidb_geo_andoyer_distance_unit_deg(double lon1_deg, double lat1_deg,
                                          double lon2_deg, double lat2_deg,
                                          double deg_to_rad,
                                          tidb_geo_ellipsoid_t p);

double tidb_geo_andoyer_distance_wgs84_deg(double lon1_deg, double lat1_deg,
                                           double lon2_deg, double lat2_deg);

/* Interleaved xy array has length 2 * n_points: [lon0, lat0, lon1, lat1, ...]. */
double tidb_geo_andoyer_length_rad(const double *xy, size_t n_points,
                                   tidb_geo_ellipsoid_t p);

double tidb_geo_andoyer_length_unit_deg(const double *xy, size_t n_points,
                                        double deg_to_rad,
                                        tidb_geo_ellipsoid_t p);

double tidb_geo_andoyer_length_wgs84_deg(const double *xy, size_t n_points);

/* Streaming / MultiLineString accumulator API. */
void tidb_geo_length_acc_init(tidb_geo_length_acc_t *acc);
void tidb_geo_length_acc_add(tidb_geo_length_acc_t *acc, double d);
void tidb_geo_length_acc_add_line_rad(tidb_geo_length_acc_t *acc,
                                      const double *xy, size_t n_points,
                                      tidb_geo_ellipsoid_t p);
void tidb_geo_length_acc_add_line_unit_deg(tidb_geo_length_acc_t *acc,
                                           const double *xy, size_t n_points,
                                           double deg_to_rad,
                                           tidb_geo_ellipsoid_t p);
double tidb_geo_length_acc_result(const tidb_geo_length_acc_t *acc);

double tidb_geo_azimuth_rad(double lon1, double lat1, double lon2, double lat2);
double tidb_geo_azimuth_deg(double lon1_deg, double lat1_deg,
                            double lon2_deg, double lat2_deg);

/* --- WKB 2D Point codecs --- */

int32_t tidb_geo_wkb_decode_stored_point(const uint8_t *buf, size_t len,
                                         tidb_geo_point_t *out);
int32_t tidb_geo_wkb_encode_stored_point(tidb_geo_point_t p,
                                         uint8_t out[TIDB_GEO_STORED_POINT_SIZE]);

int32_t tidb_geo_wkb_decode_mysql_point(const uint8_t *buf, size_t len,
                                        tidb_geo_point_t *out);
int32_t tidb_geo_wkb_encode_mysql_point(tidb_geo_point_t p,
                                        uint8_t out[TIDB_GEO_MYSQL_POINT_SIZE]);

/* --- Pinned CORE-MATH (commit b464d7d) binary64 elementary math --- */

double tidb_geo_cr_sin(double x);
double tidb_geo_cr_cos(double x);
void   tidb_geo_cr_sincos(double x, double *s, double *c);
double tidb_geo_cr_tan(double x);
double tidb_geo_cr_asin(double x);
double tidb_geo_cr_acos(double x);
double tidb_geo_cr_atan(double x);
double tidb_geo_cr_atan2(double y, double x);
double tidb_geo_cr_atanh(double x);
double tidb_geo_cr_exp(double x);
double tidb_geo_cr_log(double x);
double tidb_geo_cr_log2(double x);
double tidb_geo_cr_log10(double x);
double tidb_geo_cr_pow(double x, double y);

#ifdef __cplusplus
}
#endif

#endif /* TIDB_GEO_H */
