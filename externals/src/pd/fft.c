/* fft.c: Pd's FFT entry points, the prologue of src/d_fft_fftsg.c (Pd 0.56-5 at f009fd8d, lines 1-243) over Ooura's
 * split-radix FFT, the rest of that file, vendored unmodified as fftsg.c and included at the end (its notice is in
 * fftsg.c's own comments and in Pd's prologue, quoted below).
 *
 * The entry points, mayer_fft, mayer_ifft, mayer_realfft, mayer_realifft and pd_fft, have Pd's signatures and Pd's copy
 * loops, so they give Pd's bits. What differs is where the work tables live: Pd's prologue keeps them in globals that
 * ooura_init allocates and grows when a larger transform first runs; here they are the tables the externals runtime's
 * current state took from its heap before the constructors (externals/extrt/extrt.c, pdlang_ext_fft_points), so a
 * transform never allocates and each ctx has its own. A transform past those tables posts once for the state and leaves
 * its input as it was, as Pd's prologue does when ooura_init cannot allocate. pd_fft's work vector, an alloca in Pd's,
 * is the tables' buffer. mayer_init and mayer_term do nothing: the tables are the state's for its whole life.
 *
 * Pd's prologue says of Ooura's code:
 *
 *   This is the file, "fftsg.c" from the OOURA FFT package.  The copyright notice
 *   from Ooura's README is:
 *
 *   Copyright:
 *       Copyright(C) 1996-2001 Takuya OOURA
 *       email: ooura@mmm.t.u-tokyo.ac.jp
 *       download: http://momonga.t.u-tokyo.ac.jp/~ooura/fft.html
 *       You may use, copy, modify this code for any purpose and
 *       without fee. You may distribute this ORIGINAL package.
 *
 *   After the following prologue, the code is essentially Ooura's original, which I
 *   believe the above notice permits me to redistribute; the only change is to
 *   replace 'double' with a macro, 'FFTFLT', so that it can optionally
 *   be run in single precision for greater speed.  See Ooura's website
 *   for another, more permissive-sounding copyright notice.  -MSP
 *
 * Built as a source of the classes' library (externals/build.sh), not of the runtime: a class that calls the FFT pulls
 * it in. FFTFLT stays double, the runtime's tables' type. */
#include "m_pd.h"

/* The runtime's FFT tables of the current state for a transform of `n` points in Ooura's count, a power of two of at
 * least 4: 1 with the bit-reversal table, the cosine table and the work buffer set, or 0 when the state's tables are
 * smaller (posted once per state). Defined in externals/extrt/extrt.c ("the FFT tables"). */
int pdlang_ext_fft_tables(int n, int **bitrev, double **costab, double **buffer);

/* Pd's prototypes of Ooura's functions, as its prologue declares them: the transforms Pd's entry points do not call
 * (the cosine and sine transforms) and the threaded ones, declared but not compiled, stay unused, as in Pd's build */
#if defined(__GNUC__)
#pragma GCC diagnostic ignored "-Wunused-function"
#endif

#define FFTFLT double

static void cdft(int, int, FFTFLT *, int *, FFTFLT *);
static void rdft(int, int, FFTFLT *, int *, FFTFLT *);

static void bitrv2(int n, int *ip, FFTFLT *a);
static void bitrv208(FFTFLT *a);
static void bitrv208neg(FFTFLT *a);
static void bitrv216(FFTFLT *a);
static void bitrv216neg(FFTFLT *a);
static void bitrv2conj(int n, int *ip, FFTFLT *a);
static void cftb040(FFTFLT *a);
static void cftb1st(int n, FFTFLT *a, FFTFLT *w);
static void cftbsub(int n, FFTFLT *a, int *ip, int nw, FFTFLT *w);
static void cftf040(FFTFLT *a);
static void cftf081(FFTFLT *a, FFTFLT *w);
static void cftf082(FFTFLT *a, FFTFLT *w);
static void cftf161(FFTFLT *a, FFTFLT *w);
static void cftf162(FFTFLT *a, FFTFLT *w);
static void cftf1st(int n, FFTFLT *a, FFTFLT *w);
static void cftfsub(int n, FFTFLT *a, int *ip, int nw, FFTFLT *w);
static void cftfx41(int n, FFTFLT *a, int nw, FFTFLT *w);
static void cftleaf(int n, int isplt, FFTFLT *a, int nw, FFTFLT *w);
static void cftmdl1(int n, FFTFLT *a, FFTFLT *w);
static void cftmdl2(int n, FFTFLT *a, FFTFLT *w);
static int cfttree(int n, int j, int k, FFTFLT *a, int nw, FFTFLT *w);
static void *cftrec1_th(void *p);
static void *cftrec2_th(void *p);
static void cftrec4(int n, FFTFLT *a, int nw, FFTFLT *w);
static void cftrec4_th(int n, FFTFLT *a, int nw, FFTFLT *w);
static void cftx020(FFTFLT *a);
static void dctsub(int n, FFTFLT *a, int nc, FFTFLT *c);
static void ddct(int, int, FFTFLT *, int *, FFTFLT *);
static void ddst(int, int, FFTFLT *, int *, FFTFLT *);
static void dfct(int, FFTFLT *, FFTFLT *, int *, FFTFLT *);
static void dfst(int, FFTFLT *, FFTFLT *, int *, FFTFLT *);
static void dstsub(int n, FFTFLT *a, int nc, FFTFLT *c);
static void makect(int nc, int *ip, FFTFLT *c);
static void makeipt(int nw, int *ip);
static void makewt(int nw, int *ip, FFTFLT *w);
static void rftbsub(int n, FFTFLT *a, int nc, FFTFLT *c);
static void rftfsub(int n, FFTFLT *a, int nc, FFTFLT *c);

/* Pd's ooura_init(n) without the allocation: the state's tables for n points rounded down to a power of two; 0 (no
 * transform) below 4 points, as Pd's, or past the tables */
static int ooura_tables(int n, int **bitrev, FFTFLT **costab, FFTFLT **buffer)
{
    n = (1 << ilog2(n));
    if (n < 4)
        return (0);
    return (pdlang_ext_fft_tables(n, bitrev, costab, buffer));
}

/* -------- initialization and cleanup -------- */
void mayer_init( void)
{
}

void mayer_term( void)
{
}

/* -------- public routines -------- */
void mayer_fht(t_sample *fz, int n)
{
    (void)fz; (void)n;
    post("FHT: not yet implemented");
}

static void mayer_dofft(t_sample *fz1, t_sample *fz2, int n, int sgn)
{
    FFTFLT *buf, *fp3, *costab;
    int i, *bitrev;
    t_sample *fp1, *fp2;
    if (!ooura_tables(2*n, &bitrev, &costab, &buf))
        return;
    for (i = 0, fp1 = fz1, fp2 = fz2, fp3 = buf; i < n; i++)
    {
        fp3[0] = *fp1++;
        fp3[1] = *fp2++;
        fp3 += 2;
    }
    cdft(2*n, sgn, buf, bitrev, costab);
    for (i = 0, fp1 = fz1, fp2 = fz2, fp3 = buf; i < n; i++)
    {
        *fp1++ = fp3[0];
        *fp2++ = fp3[1];
        fp3 += 2;
    }
}

void mayer_fft(int n, t_sample *fz1, t_sample *fz2)
{
    mayer_dofft(fz1, fz2, n, -1);
}

void mayer_ifft(int n, t_sample *fz1, t_sample *fz2)
{
    mayer_dofft(fz1, fz2, n, 1);
}

void mayer_realfft(int n, t_sample *fz)
{
    FFTFLT *buf, *fp3, *costab;
    int i, nover2 = n/2, *bitrev;
    t_sample *fp1, *fp2;
    if (!ooura_tables(n, &bitrev, &costab, &buf))
        return;
    for (i = 0, fp1 = fz, fp3 = buf; i < n; i++, fp1++, fp3++)
        buf[i] = fz[i];
    rdft(n, 1, buf, bitrev, costab);
    fz[0] = buf[0];
    fz[nover2] = buf[1];
    for (i = 1, fp1 = fz+1, fp2 = fz+(n-1), fp3 = buf+2; i < nover2;
        i++, fp1++, fp2--, fp3 += 2)
            *fp1 = fp3[0], *fp2 = fp3[1];
}

void mayer_realifft(int n, t_sample *fz)
{
    FFTFLT *buf, *fp3, *costab;
    int i, nover2 = n/2, *bitrev;
    t_sample *fp1, *fp2;
    if (!ooura_tables(n, &bitrev, &costab, &buf))
        return;
    buf[0] = fz[0];
    buf[1] = fz[nover2];
    for (i = 1, fp1 = fz+1, fp2 = fz+(n-1), fp3 = buf+2; i < nover2;
        i++, fp1++, fp2--, fp3 += 2)
            fp3[0] = *fp1, fp3[1] = *fp2;
    rdft(n, -1, buf, bitrev, costab);
    for (i = 0, fp1 = fz, fp3 = buf; i < n; i++, fp1++, fp3++)
        fz[i] = 2*buf[i];
}

    /* ancient ISPW-like version, used in fiddle~ and perhaps other externs
    here and there. */
void pd_fft(t_float *buf, int npoints, int inverse)
{
    FFTFLT *buf2, *bp2, *costab;
    t_float *fp;
    int i, *bitrev;
    if (!ooura_tables(2*npoints, &bitrev, &costab, &buf2))
        return;
    for (i = 0, bp2 = buf2, fp = buf; i < 2 * npoints; i++, bp2++, fp++)
        *bp2 = *fp;
    cdft(2*npoints, (inverse ? 1 : -1), buf2, bitrev, costab);
    for (i = 0, bp2 = buf2, fp = buf; i < 2 * npoints; i++, bp2++, fp++)
        *fp = *bp2;
}

/* Ooura's functions; the threaded paths are not compiled (no USE_CDFT_PTHREADS / USE_CDFT_WINTHREADS) */
#include "fftsg.c"
