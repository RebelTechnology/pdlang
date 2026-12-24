/* Calls each of the 32 `-fmath=host` imports of owl_hostmath.c once, at one argument inside its domain, and
 * prints, per import, what it maps to ("owl" / "libm"), its value, libm's double value and the relative
 * difference. Exit status 1 when an import's value is not finite or a libm-mapped import differs from libm.
 * Built by build_owl_hostmath.sh:  OUT_DIR/hostmath_check */
#include <math.h>
#include <stdio.h>
#include <string.h>

#include "owl_hostmath.h"

typedef struct {
    const char *name;          /* the double libm name */
    double x, y;               /* the argument(s); y only for two-argument functions */
    double (*ref)(double);     /* libm, one argument */
    double (*ref2)(double, double);
    float (*f1)(float);
    double (*d1)(double);
    float (*f2)(float, float);
    double (*d2)(double, double);
} import_t;

static const import_t IMPORTS[] = {
    {"exp", 1.25, 0, exp, NULL, pdlang_expf, pdlang_exp, NULL, NULL},
    {"expm1", 0.01, 0, expm1, NULL, pdlang_expm1f, pdlang_expm1, NULL, NULL},
    {"log", 3.5, 0, log, NULL, pdlang_logf, pdlang_log, NULL, NULL},
    {"log2", 3.5, 0, log2, NULL, pdlang_log2f, pdlang_log2, NULL, NULL},
    {"log10", 3.5, 0, log10, NULL, pdlang_log10f, pdlang_log10, NULL, NULL},
    {"log1p", 0.01, 0, log1p, NULL, pdlang_log1pf, pdlang_log1p, NULL, NULL},
    {"pow", 2.5, 1.5, NULL, pow, NULL, NULL, pdlang_powf, pdlang_pow},
    {"sin", 0.75, 0, sin, NULL, pdlang_sinf, pdlang_sin, NULL, NULL},
    {"cos", 0.75, 0, cos, NULL, pdlang_cosf, pdlang_cos, NULL, NULL},
    {"asin", 0.5, 0, asin, NULL, pdlang_asinf, pdlang_asin, NULL, NULL},
    {"acos", 0.5, 0, acos, NULL, pdlang_acosf, pdlang_acos, NULL, NULL},
    {"atan", 0.5, 0, atan, NULL, pdlang_atanf, pdlang_atan, NULL, NULL},
    {"atan2", 0.5, -0.25, NULL, atan2, NULL, NULL, pdlang_atan2f, pdlang_atan2},
    {"sinh", 0.5, 0, sinh, NULL, pdlang_sinhf, pdlang_sinh, NULL, NULL},
    {"cosh", 0.5, 0, cosh, NULL, pdlang_coshf, pdlang_cosh, NULL, NULL},
    {"cbrt", 27.5, 0, cbrt, NULL, pdlang_cbrtf, pdlang_cbrt, NULL, NULL},
};

static int report(const char *name, const char *suffix, const char *map, double got, double want, double tol)
{
    double rel = want != 0 ? fabs(got - want) / fabs(want) : fabs(got);
    int bad = !isfinite(got) || (!strcmp(map, "libm") && rel > tol);
    printf("pdlang_%s%-2s %-4s value=% .9g libm=% .17g rel=%.3e%s\n", name, suffix, map, got, want, rel,
           bad ? "  BAD" : "");
    return bad;
}

int main(void)
{
    int bad = 0, n = 0;
    uint32_t ps, ls;
    owl_hostmath_tables(OWL_TABLES_FIRMWARE);
    owl_hostmath_table_sizes(&ps, &ls);
    printf("tables: firmware (pow %u entries, log %u entries)\n", ps, ls);
    for (size_t i = 0; i < sizeof IMPORTS / sizeof IMPORTS[0]; ++i) {
        const import_t *m = &IMPORTS[i];
        const char *map = owl_hostmath_kernel(m->name);
        double want = m->ref ? m->ref(m->x) : m->ref2(m->x, m->y);
        double gf = m->f1 ? m->f1((float)m->x) : m->f2((float)m->x, (float)m->y);
        double gd = m->d1 ? m->d1(m->x) : m->d2(m->x, m->y);
        /* a libm-mapped binary32 import is libm's float function: within a few float ulps of the double */
        bad |= report(m->name, "f", map, gf, want, 4e-7);
        bad |= report(m->name, "", map, gd, want, 0.0);
        n += 2;
    }
    printf("hostmath_check: %d imports called, %s\n", n, bad ? "FAIL" : "OK");
    return bad;
}
