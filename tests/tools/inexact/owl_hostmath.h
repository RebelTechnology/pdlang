/* The `-fmath=host` imports and the OWL map's controls (owl_hostmath.c). */
#ifndef PDLANG_OWL_HOSTMATH_H
#define PDLANG_OWL_HOSTMATH_H

#include <stdint.h>

enum { OWL_TABLES_FIRMWARE = 0, OWL_TABLES_FALLBACK = 1 };

int owl_hostmath_tables(int which);
void owl_hostmath_table_sizes(uint32_t *pow_size, uint32_t *log_size);
const char *owl_hostmath_kernel(const char *libm_name);

float pdlang_expf(float x);    double pdlang_exp(double x);
float pdlang_expm1f(float x);  double pdlang_expm1(double x);
float pdlang_logf(float x);    double pdlang_log(double x);
float pdlang_log2f(float x);   double pdlang_log2(double x);
float pdlang_log10f(float x);  double pdlang_log10(double x);
float pdlang_log1pf(float x);  double pdlang_log1p(double x);
float pdlang_powf(float x, float y);    double pdlang_pow(double x, double y);
float pdlang_sinf(float x);    double pdlang_sin(double x);
float pdlang_cosf(float x);    double pdlang_cos(double x);
float pdlang_asinf(float x);   double pdlang_asin(double x);
float pdlang_acosf(float x);   double pdlang_acos(double x);
float pdlang_atanf(float x);   double pdlang_atan(double x);
float pdlang_atan2f(float y, float x);  double pdlang_atan2(double y, double x);
float pdlang_sinhf(float x);   double pdlang_sinh(double x);
float pdlang_coshf(float x);   double pdlang_cosh(double x);
float pdlang_cbrtf(float x);   double pdlang_cbrt(double x);

#endif
