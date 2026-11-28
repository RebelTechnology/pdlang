/*
 * The libm map of `pdlang -fmath=host` (docs/USER-GUIDE.md, "Maths from the host").
 *
 * With -fmath=host the object calls pdlang_<libm name> for each transcendental maths function
 * instead of libm: pdlang_expf for expf, pdlang_pow for pow, ... (-emit-header declares the ones
 * an object calls). A host with its own kernels (a device's table-driven expf, say) defines
 * those; this file defines every import as the libm function itself, so an object built with
 * -fmath=host and linked with it renders exactly what the default build renders.
 *
 * Link it with the object and -lm. A definition the object does not call is harmless. The file includes the shared
 * header by its path in the repo, so each definition is checked against the prototype pdlang.h declares (and gets
 * its C linkage in a C++ compile) with no -I.
 */
#include <math.h>

#include "../../include/pdlang.h"

/* In C++ the definitions are in an extern "C" block too, so a mismatch is an error, not an overload. */
#ifdef __cplusplus
extern "C" {
#endif

#define PDLANG_UNARY(name)                                                                         \
  float pdlang_##name##f(float x) { return name##f(x); }                                           \
  double pdlang_##name(double x) { return name(x); }

#define PDLANG_BINARY(name)                                                                        \
  float pdlang_##name##f(float x, float y) { return name##f(x, y); }                               \
  double pdlang_##name(double x, double y) { return name(x, y); }

PDLANG_UNARY(exp)
PDLANG_UNARY(exp2)
PDLANG_UNARY(expm1)
PDLANG_UNARY(log)
PDLANG_UNARY(log2)
PDLANG_UNARY(log10)
PDLANG_UNARY(log1p)
PDLANG_BINARY(pow)
PDLANG_UNARY(sin)
PDLANG_UNARY(cos)
PDLANG_UNARY(tan)
PDLANG_UNARY(asin)
PDLANG_UNARY(acos)
PDLANG_UNARY(atan)
PDLANG_BINARY(atan2)
PDLANG_UNARY(sinh)
PDLANG_UNARY(cosh)
PDLANG_UNARY(tanh)
PDLANG_UNARY(asinh)
PDLANG_UNARY(acosh)
PDLANG_UNARY(atanh)
PDLANG_UNARY(cbrt)
PDLANG_UNARY(erf)
PDLANG_UNARY(erfc)

#ifdef __cplusplus
}
#endif
