/* Kernel accuracy of the two inexact builds, per object, over its input domain (docs/DESIGN-inexact.md section 3).
 *
 * For each object measured on the pedal (mtof~, ftom~, dbtorms~, rmstodb~, exp~, expr~ pow($v1, 1.5),
 * expr~ sin($v1)) it evaluates, at N evenly spaced inputs of a domain (log-spaced for ftom~ / rmstodb~ / pow,
 * whose inputs are frequencies and amplitudes), the object's Pd 0.56-5 formula (src/d_math.c, src/x_vexp_fun.c at
 * f009fd8d) as
 *   ref           Pd's double expression, unrounded (libm double): the reference of every other case
 *   pd            Pd's output: ref rounded to binary32 (t_sample); the floor any binary32 output has
 *   owl-firmware  pdlang mode with -fmath=host and the OWL map (owl_hostmath.c), firmware-size tables
 *   owl-fallback  the same with OwlProgram's committed fallback tables
 *   single        the -fprecision=single case: Pd's formula in binary32 throughout (float constants, the
 *                 float libm function, float arithmetic), what hvcc mode computes
 * and prints the largest error against ref (and where), and its RMS, in the object's unit: cents for a pitch
 * output (mtof~: 1200 log2(got / ref); ftom~: 100 (got - ref), its output being MIDI pitch), dB for an amplitude
 * (dbtorms~, exp~, pow: 20 log10(got / ref); rmstodb~: got - ref, its output being dB), and relative error
 * |got - ref| / |ref| beside it for a frequency or amplitude output (0 for ftom~ / rmstodb~ / sin, whose outputs
 * cross 0); sin's error is absolute.
 * The -fmath=host cases follow pdlang mode's import widths (the imports listed per object in the pedal measurement): mtof~ /
 * dbtorms~ call the binary64 `exp`, ftom~ / rmstodb~ the binary64 `log`, expr~ pow() the binary64 `pow`, exp~
 * the binary32 `expf`, expr~ sin() the binary32 `sinf`; the arithmetic around a binary64 call stays double.
 *
 * Usage: kernel_err [N]   (default N = 2^22 inputs per object; the output is a TSV on stdout) */
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "owl_hostmath.h"

#define LOGTEN 2.302585092994046

enum { CASE_PD, CASE_FW, CASE_FB, CASE_SINGLE, NCASES };
static const char *const CASE_NAME[NCASES] = {"pd", "owl-firmware", "owl-fallback", "single"};

enum { M_CENTS_RATIO, M_CENTS_MIDI, M_DB_RATIO, M_DB_DIFF, M_ABS };
static const char *const METRIC_NAME[] = {"cents", "cents", "dB", "dB", "abs"};

typedef struct {
    const char *object;
    double lo, hi;
    int logspace;
    int metric;
    double (*ref)(double x);
    float (*eval)(float x, int c);   /* c: CASE_FW / CASE_FB (the map, its tables already selected) or CASE_SINGLE */
} object_t;

/* ---- Pd's formulas: ref in double; eval per case */

static double mtof_ref(double f) { return 8.17579891564 * exp(.0577622650 * f); }
static float mtof_eval(float f, int c)
{
    if (c == CASE_SINGLE)
        return 8.17579891564f * expf(.0577622650f * f);
    return (float)(8.17579891564 * pdlang_exp(.0577622650 * f));
}

static double ftom_ref(double f) { return 17.3123405046 * log(.12231220585 * f); }
static float ftom_eval(float f, int c)
{
    if (c == CASE_SINGLE)
        return 17.3123405046f * logf(.12231220585f * f);
    return (float)(17.3123405046 * pdlang_log(.12231220585 * f));
}

static double dbtorms_ref(double f) { return exp((LOGTEN * 0.05) * (f - 100.)); }
static float dbtorms_eval(float f, int c)
{
    if (c == CASE_SINGLE)
        return expf((float)(LOGTEN * 0.05) * (f - 100.f));
    return (float)pdlang_exp((LOGTEN * 0.05) * (f - 100.));
}

static double rmstodb_ref(double f) { return 100 + 20. / LOGTEN * log(f); }
static float rmstodb_eval(float f, int c)
{
    if (c == CASE_SINGLE)
        return 100.f + (float)(20. / LOGTEN) * logf(f);
    return (float)(100 + 20. / LOGTEN * pdlang_log(f));
}

static double exp_ref(double x) { return exp(x); }
static float exp_eval(float x, int c) { return c == CASE_SINGLE ? expf(x) : pdlang_expf(x); }

static double pow_ref(double x) { return pow(x, 1.5); }
static float pow_eval(float x, int c) { return c == CASE_SINGLE ? powf(x, 1.5f) : (float)pdlang_pow(x, 1.5); }

static double sin_ref(double x) { return sin(x); }
static float sin_eval(float x, int c) { return c == CASE_SINGLE ? sinf(x) : pdlang_sinf(x); }

/* the domains: mtof~ over MIDI 0..127 (8.18 Hz .. 12.5 kHz) and ftom~ over the same frequencies; dbtorms~ over
   0..120 dB and rmstodb~ over the same amplitudes (1e-5 .. 10); exp~ over [-10, 10]; pow($v1, 1.5) over a phasor~'s
   [0, 1) as the pedal probe fed it (from 1e-6: pow's relative error at 0 is 0/0); sin over one period */
static const object_t OBJECTS[] = {
    {"mtof~", 0.0, 127.0, 0, M_CENTS_RATIO, mtof_ref, mtof_eval},
    {"ftom~", 8.17579891564, 12543.853951, 1, M_CENTS_MIDI, ftom_ref, ftom_eval},
    {"dbtorms~", 0.0, 120.0, 0, M_DB_RATIO, dbtorms_ref, dbtorms_eval},
    {"rmstodb~", 1e-5, 10.0, 1, M_DB_DIFF, rmstodb_ref, rmstodb_eval},
    {"exp~", -10.0, 10.0, 0, M_DB_RATIO, exp_ref, exp_eval},
    {"expr~ pow($v1,1.5)", 1e-6, 1.0, 1, M_DB_RATIO, pow_ref, pow_eval},
    {"expr~ sin($v1)", -3.14159265358979, 3.14159265358979, 0, M_ABS, sin_ref, sin_eval},
};

/* error of got against ref in the object's unit (signed), and the relative error */
static double unit_err(int metric, double got, double ref)
{
    switch (metric) {
    case M_CENTS_RATIO: return 1200.0 * log2(got / ref);
    case M_CENTS_MIDI: return 100.0 * (got - ref);
    case M_DB_RATIO: return 20.0 * log10(got / ref);
    case M_DB_DIFF: return got - ref;
    default: return got - ref;
    }
}

int main(int argc, char **argv)
{
    long n = 1L << 22;
    if (argc > 1) {
        if (!strcmp(argv[1], "--help") || !strcmp(argv[1], "-h")) {
            printf("usage: kernel_err [N]  (N inputs per object, default %ld; TSV on stdout)\n", n);
            return 0;
        }
        n = strtol(argv[1], NULL, 10);
        if (n < 2) {
            fprintf(stderr, "kernel_err: N must be >= 2\n");
            return 2;
        }
    }
    uint32_t ps, ls;
    owl_hostmath_tables(OWL_TABLES_FIRMWARE);
    owl_hostmath_table_sizes(&ps, &ls);
    printf("# firmware tables: pow %u, log %u entries; ", ps, ls);
    owl_hostmath_tables(OWL_TABLES_FALLBACK);
    owl_hostmath_table_sizes(&ps, &ls);
    printf("fallback tables: pow %u, log %u entries; %ld inputs per object\n", ps, ls, n);
    printf("object\tcase\tdomain\tunit\tmax_err\tat_input\trms_err\tmax_rel\n");
    for (size_t k = 0; k < sizeof OBJECTS / sizeof OBJECTS[0]; ++k) {
        const object_t *o = &OBJECTS[k];
        for (int c = 0; c < NCASES; ++c) {
            if (c == CASE_FW)
                owl_hostmath_tables(OWL_TABLES_FIRMWARE);
            if (c == CASE_FB)
                owl_hostmath_tables(OWL_TABLES_FALLBACK);
            double emax = 0, at = o->lo, sum2 = 0, rmax = 0;
            long used = 0;
            for (long i = 0; i < n; ++i) {
                double t = (double)i / (double)(n - 1);
                double xd = o->logspace ? o->lo * pow(o->hi / o->lo, t) : o->lo + (o->hi - o->lo) * t;
                float x = (float)xd;       /* the object's input is a binary32 signal */
                double ref = o->ref((double)x);
                double got = c == CASE_PD ? (double)(float)ref : (double)o->eval(x, c);
                if (!isfinite(got) || !isfinite(ref))
                    continue;
                if ((o->metric == M_CENTS_RATIO || o->metric == M_DB_RATIO) && (ref <= 0 || got <= 0))
                    continue;
                double e = unit_err(o->metric, got, ref);
                /* relative error only where the output is a ratio quantity (a frequency or an amplitude): a MIDI
                   pitch or a dB output crosses 0, so its relative error says nothing */
                int ratio = o->metric == M_CENTS_RATIO || o->metric == M_DB_RATIO;
                double rel = ratio && ref != 0 ? fabs(got - ref) / fabs(ref) : 0;
                if (fabs(e) > fabs(emax)) {
                    emax = e;
                    at = x;
                }
                if (rel > rmax)
                    rmax = rel;
                sum2 += e * e;
                ++used;
            }
            printf("%s\t%s\t[%g, %g]%s\t%s\t%.4g\t%.9g\t%.4g\t%.4g\n", o->object, CASE_NAME[c], o->lo, o->hi,
                   o->logspace ? " log" : "", METRIC_NAME[o->metric], fabs(emax), at,
                   used ? sqrt(sum2 / used) : 0.0, rmax);
        }
    }
    return 0;
}
