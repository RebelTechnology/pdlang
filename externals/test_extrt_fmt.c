/* test_extrt_fmt.c: the formatter of the externals runtime's Cortex-M build (extrt.c under -DEXTRT_NO_STDIO) against the
 * host's vsnprintf, and the runtime's refusal of an instance heap the patch's externals block does not hold.
 *
 *   cc -O1 -I externals/include -o test_extrt_fmt externals/test_extrt_fmt.c -lm && ./test_extrt_fmt
 *
 * The file includes extrt.c, so `extrt_vformat` and the runtime's own state are the code the library is built from.
 * Compared byte for byte with vsnprintf (glibc):
 *  - every format string the runtime and the classes pass to post / pd_error / logpost / bug / say (the lists below come from
 *    `git grep -n -E "(post|pd_error|logpost|bug)\(" -- externals/src | grep %` and `grep -n 'say(\|post(\|pd_error(' extrt.c`),
 *  - a grid of integers and strings, and of the conversions and widths of the integer formats,
 *  - doubles: the values the classes print (|x| < 1e9) at six decimals and at `%5.2f`, then the whole double range (random
 *    bit patterns, denormals, ties, inf, nan, -0.0) at `%f %e %g` and precisions up to the formatter's 40.
 * Also: a buffer of any size is terminated and never written past, and an instance heap (`pdlang_ext_heap`) past the
 * block's heap table, or a heap block at an address 16 does not divide, posts once and is counted (`pdlang_extrt_failed` of the block).
 * Exit status 0 when every check holds. */
#ifndef EXTRT_NO_STDIO
#define EXTRT_NO_STDIO 1
#endif
#include <float.h>
#include <limits.h>
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include "extrt/extrt.c"

static long checks, fails;

static void report(const char *fmt, const char *want, const char *got)
{
    if (fails++ < 40) printf("MISMATCH %s\n  vsnprintf: %s\n  runtime:      %s\n", fmt, want, got);
}

/* the same format and arguments through vsnprintf and the runtime's formatter */
static void cmp(const char *fmt, ...)
{
    static char a[4096], b[4096];
    va_list ap, bp;
    va_start(ap, fmt);
    va_copy(bp, ap);
    vsnprintf(a, sizeof a, fmt, ap);
    extrt_vformat(b, sizeof b, fmt, bp);
    va_end(ap);
    va_end(bp);
    checks++;
    if (strcmp(a, b)) report(fmt, a, b);
}

/* the same, into a buffer of `n` bytes: equal text, terminated, and the bytes past n untouched */
static void cmp_n(size_t n, const char *fmt, ...)
{
    char a[64], b[64];
    va_list ap, bp;
    size_t i;
    memset(a, 0x55, sizeof a);
    memset(b, 0x55, sizeof b);
    va_start(ap, fmt);
    va_copy(bp, ap);
    vsnprintf(a, n, fmt, ap);
    extrt_vformat(b, n, fmt, bp);
    va_end(ap);
    va_end(bp);
    checks++;
    if (n && strcmp(a, b)) report(fmt, a, b);
    for (i = n; i < sizeof b; i++)
        if (b[i] != 0x55) { report(fmt, "(bytes past the buffer untouched)", "(a byte past the buffer was written)"); break; }
}

static void extrt_format(char *buf, size_t n, const char *fmt, ...)
{
    va_list ap;
    va_start(ap, fmt);
    extrt_vformat(buf, n, fmt, ap);
    va_end(ap);
}

static double from_bits(uint64_t u)
{
    double d;
    memcpy(&d, &u, sizeof d);
    return d;
}

static uint64_t rng = 0x9e3779b97f4a7c15ull;
static uint64_t next(void)
{
    rng ^= rng << 13; rng ^= rng >> 7; rng ^= rng << 17;
    return rng;
}
static double unit(void) { return (double)(next() >> 11) / 9007199254740992.0; } /* [0, 1) */

static const char *const dfmts[] = {
    "%f", "%.0f", "%.1f", "%.2f", "%5.2f", "%10.3f", "%-12.4f|", "%012.3f", "%.10f", "%.15f", "%.20f", "%.40f",
    "%e", "%.0e", "%.3e", "%.10e", "%.17e", "%.30e", "%g", "%.0g", "%.1g", "%.3g", "%.9g", "%.17g", "%.30g", "%12g", "%-12g|", "%012g",
};
#define NDFMT ((int)(sizeof dfmts / sizeof *dfmts))

static void all_formats(double x)
{
    int i;
    for (i = 0; i < NDFMT; i++) cmp(dfmts[i], x);
}

static char lines[8][256];
static int nlines;
static void hook(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    if (nlines < 8) { strncpy(lines[nlines], line, 255); lines[nlines][255] = 0; }
    nlines++;
}

int main(void)
{
    static const int ints[] = {0, 1, -1, 9, 10, 11, 99, 100, 255, 256, 12345, -12345, 65535, 65536, 999999999, INT_MAX, INT_MIN, INT_MIN + 1};
    static const long longs[] = {0, 1, -1, 4294967295L, 4294967296L, LONG_MAX, LONG_MIN};
    static const char *const ifmts[] = {"%d", "%i", "%u", "%x", "%X", "%2d", "%5d", "%-5d|", "%05d", "%-05d|", "%12d", "%012d", "%*d"};
    static const char *const lfmts[] = {"%ld", "%lu", "%lx", "%zu", "%zd", "%zx", "%20ld", "%-20lu|", "%020ld"};
    static const char *const sfmts[] = {"%s", "%5s", "%-8s|", "%.3s", "%8.3s", "%.0s", "%-.2s|"};
    static char big[1600];
    const char *strs[6];
    size_t i, j, k;
    int v;

    /* the formats of the runtime and the classes (see the header), with arguments of the kinds they get */
    cmp("pdlang: %s %s full (%lu bytes requested), %s", "choice", "heap", (unsigned long)16385, "message dropped");
    cmp("pdlang: %s %s full (%lu bytes requested), %s", "?", "heap", (unsigned long)1, "call abandoned");
    cmp("pdlang: %s %s full (%lu bytes requested), %s", "bob~", "object pool", (unsigned long)176, "call abandoned");
    cmp("pdlang: symbol table full, '%s' not interned", "a-symbol");
    cmp("pdlang: class table full");
    cmp("class %s: sorry: only %d creation args allowed", "avg~", 5);
    cmp("pdlang: class %s: method table full", "svf~");
    cmp("warning: signal method overrides class_mainsignalin");
    cmp("warning: %s: float method overwritten", "bob~");
    cmp("pdlang: pd_new outside a constructor");
    cmp("pdlang: %s outlet %d emitted a message of an undeclared shape, dropped", "choice", 0);
    cmp("%s: float unexpected for signal input", "lrshift~");
    cmp("%s: no method for '%s'", "avg~", "foo");
    cmp("inlet: expected '%s' but got '%s'", "float", "symbol");
    cmp("bad arguments for message '%s' to object '%s'", "add", "choice");
    cmp("pdlang: dsp chain full");
    cmp("pdlang: dsp_add: %d arguments", 99);
    cmp("pdlang: multichannel signals are not supported (%d channels)", 2);
    cmp("bad arguments for object '%s'", "scale~");
    cmp("pdlang: %s: no such class", "nosuch");
    cmp("pdlang: %s: let shape differs from its descriptor (inlets %s, outlets %s)", "avg~", "sc", "c");
    cmp("bad arguments for message '%s'", "foo");
    cmp("pdlang: the patch's externals need %u bytes of heap, the library holds %lu", 70000u, (unsigned long)65536);
    cmp("error estimate unavailable (not compiled in)");
    cmp("[cyclone/pow~] is deprecated, consider adapting and using vanilla's [pow~] instead");
    for (i = 0; i < 12; i++) {
        cmp("state %d: %f", (int)i, (double)(float)(unit() * 2 - 1));
        cmp("saturation %f", (double)(float)(unit() * 3));
        cmp("oversample %d", (int)i);
        cmp("%2d age %2d w %5.2f %5.2f %5.2f %5.2f %5.2f %5.2f %5.2f %5.2f %5.2f %5.2f", (int)i, (int)(i * 7), 0.1, 0.25, 1.0, 0.005,
            -0.125, 99.995, 100.0, 0.0, 12.345, (double)(float)unit());
    }
    cmp("100%% of %d", 3);

    /* integers */
    for (i = 0; i < sizeof ints / sizeof *ints; i++)
        for (j = 0; j < sizeof ifmts / sizeof *ifmts; j++) {
            if (!strcmp(ifmts[j], "%*d")) { cmp(ifmts[j], 7, ints[i]); cmp(ifmts[j], -7, ints[i]); }
            else cmp(ifmts[j], ints[i]);
        }
    for (i = 0; i < sizeof longs / sizeof *longs; i++)
        for (j = 0; j < sizeof lfmts / sizeof *lfmts; j++) cmp(lfmts[j], longs[i]);
    for (v = -3000; v <= 3000; v += 7) { cmp("%d", v); cmp("%4d|%-4d|%04d", v, v, v); }
    for (i = 0; i < 20000; i++) {
        uint64_t r = next();
        cmp("%d %u %x %lu %ld", (int)r, (unsigned)(r >> 7), (unsigned)(r >> 11), (unsigned long)r, (long)(r >> 3));
    }

    /* strings and characters */
    memset(big, 'x', sizeof big - 1);
    big[sizeof big - 1] = 0;
    strs[0] = ""; strs[1] = "a"; strs[2] = "hello"; strs[3] = "a string of thirty-odd characters!!"; strs[4] = big; strs[5] = 0;
    for (i = 0; i < 6; i++)
        for (j = 0; j < sizeof sfmts / sizeof *sfmts; j++) cmp(sfmts[j], strs[i] ? strs[i] : "(null-not-passed)");
    cmp("%s", (const char *)0);
    cmp("%s %s %s", big, big, "end");
    for (i = 0; i < 256; i++) cmp("%c|%3c|%-3c|", (int)i, (int)i, (int)i);

    /* truncation: a buffer of every small size */
    for (k = 0; k < 24; k++) {
        cmp_n(k, "%s", "hello, world, again and again");
        cmp_n(k, "%d %f", 123456, 3.14159265358979);
        cmp_n(k, "%20d|", 1);
        cmp_n(k, "");
    }

    /* doubles: the values the classes print, at their formats */
    {
        long before = checks;
        for (i = 0; i < 60000; i++) {
            double x = (unit() * 2 - 1) * 1e9;
            cmp("%f", x); cmp("%5.2f", x); cmp("%f", (double)(float)x);
            x = (unit() * 2 - 1) * pow(10.0, (double)((int)(next() % 14) - 7));
            cmp("%f", x); cmp("%5.2f", x); cmp("%f", (double)(float)x);
        }
        for (i = 0; i < 2000; i++) {                       /* exact ties and near ties at six decimals */
            double x = (double)(next() % 2000001) / 1048576.0 * 1000.0 + (double)(next() % 9) * 5e-7;
            cmp("%f", x); cmp("%f", -x); cmp("%f", ldexp((double)(next() % 1000001), -7 - (int)(next() % 20)));
        }
        printf("classes' range (|x| < 1e9, %%f and %%5.2f): %ld compares\n", checks - before);
    }

    /* doubles: the whole range at %f %e %g */
    {
        static const double special[] = {
            0.0, 1.0, -1.0, 0.5, 0.1, 0.2, 0.3, 1.0 / 3, 2.0 / 3, 1e-7, 5e-7, 1.5e-6, 2.5e-7, 0.0078125, 0.0000005, 123456.789,
            999999.9999995, 9.9999995, 99999.95, 0.9999995, 1e9 - 0.5, 1e15, 1e16, 1e17, 1e21, 1e22, 1e23, 123456789012345678.0, 1e100, 1e300,
            DBL_MAX, DBL_MIN, DBL_EPSILON, 4.9406564584124654e-324, 2.2250738585072009e-308, 1e-300, 1e-5, 9.5, 0.95, 0.095, 100.0, 1000000.0,
            999999.5, 0.00001, 0.0001, 0.000123456, 1234567.0, 5e-324, 65536.0, 4294967296.0, 18446744073709551616.0,
        };
        for (i = 0; i < sizeof special / sizeof *special; i++) { all_formats(special[i]); all_formats(-special[i]); }
        all_formats(-0.0);
        all_formats(from_bits(0x7ff0000000000000ull));      /* inf */
        all_formats(from_bits(0xfff0000000000000ull));      /* -inf */
        all_formats(from_bits(0x7ff8000000000000ull));      /* nan */
        all_formats(from_bits(0xfff8000000000000ull));      /* -nan */
        all_formats(from_bits(0x7ff0000000000001ull));      /* a signalling nan */
        cmp("%8f|%-8f|%08f|%8e|%8g", from_bits(0x7ff0000000000000ull), from_bits(0xfff0000000000000ull), from_bits(0x7ff8000000000000ull),
            from_bits(0xfff8000000000000ull), 0.0);
        for (i = 0; i < 12000; i++) all_formats(from_bits(next()));                         /* any bit pattern */
        for (i = 0; i < 6000; i++) all_formats(from_bits(next() & 0x800fffffffffffffull)); /* denormals */
        for (i = 0; i < 6000; i++) all_formats((unit() * 2 - 1) * 1e9);
        for (i = 0; i < 6000; i++) all_formats((unit() * 2 - 1) * pow(10.0, (double)((int)(next() % 40) - 20)));
        for (i = 0; i < 6000; i++) all_formats(ldexp((double)(next() % 1048576), -1 - (int)(next() % 40)));   /* exact binary fractions: ties */
        for (i = 0; i < 3000; i++) all_formats((double)(next() % 100000) / 1000.0);                              /* decimal-looking values */
        for (i = 0; i < 3000; i++) all_formats(round(unit() * 1e6) * pow(10.0, (double)((int)(next() % 30) - 15)));
    }

    /* a precision past the formatter's 40 is 40 */
    {
        char a[200], b[200];
        extrt_format(a, sizeof a, "%.60f", 0.1);
        snprintf(b, sizeof b, "%.40f", 0.1);
        checks++;
        if (strcmp(a, b)) report("%.60f", b, a);
    }

    /* pdlang_ext_heap past the block's heap table: one post, one count; the heaps that fill it exactly, none. The runtime
     * starts on a block of the counts' extrt_block_bytes, as a compiled patch's does, with a heap table of HEAP bytes,
     * which two instance heaps of HEAP - 16 and 16 bytes fill; a third heap of 1 byte (16 once rounded) is past it. A heap
     * block of its own at an address 16 does not divide is refused the same way. */
    {
        enum { HEAP = 4096 };
        static const struct pdlang_ext_counts n = {HEAP, 256, 1, 1, 1, 1, 1, 1, 16, 256, 16};
        static unsigned char block[65536] __attribute__((aligned(16)));
        char want[256];
        pdlang_ext_hooks(hook, 0, 0);
        checks++;
        if (extrt_block_bytes(&n) > sizeof block || !pdlang_ext_start_block(block, extrt_block_bytes(&n), &n, 48000, 0)) {
            fails++;
            printf("the runtime did not start on a block of %lu bytes\n", (unsigned long)extrt_block_bytes(&n));
        }
        pdlang_ext_heap(block, 0,HEAP - 16);
        pdlang_ext_heap(block, 0,16);
        checks++;
        if (nlines != 0 || pdlang_extrt_failed(block) != 0) { fails++; printf("heaps that fill the table posted or failed (%d lines, failed %d)\n", nlines, pdlang_extrt_failed(block)); }
        pdlang_ext_heap(block, 0,1);
        snprintf(want, sizeof want, "pdlang: the patch's externals need %lu bytes of heap, the externals block holds %lu",
            (unsigned long)HEAP + 16, (unsigned long)HEAP);
        checks++;
        if (nlines != 1 || strcmp(lines[0], want) || pdlang_extrt_failed(block) != 1) {
            fails++;
            printf("pdlang_ext_heap past the table: %d lines, first \"%s\", failed %d; wanted one line \"%s\" and failed 1\n", nlines, lines[0],
                pdlang_extrt_failed(block), want);
        } else printf("pdlang_ext_heap(0, 1) past the %lu-byte heap table: 1 post \"%s\", pdlang_extrt_failed(block) = 1\n",
            (unsigned long)HEAP, lines[0]);
        pdlang_ext_heap(block, block + sizeof block - 1032, 1024);
        checks++;
        if (nlines != 2 || strcmp(lines[1], "pdlang: the heap block of 1024 bytes is not at an address 16 divides") || pdlang_extrt_failed(block) != 2) {
            fails++;
            printf("a heap block at an address 16 does not divide: %d lines, failed %d\n", nlines, pdlang_extrt_failed(block));
        }
    }

    printf("test_extrt_fmt: %ld checks, %ld failures\n", checks, fails);
    return fails ? 1 : 0;
}
