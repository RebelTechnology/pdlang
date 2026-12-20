/* test_extrt_qrsqrt.c: the runtime's qrsqrt and qsqrt give the bits of Pd's own (src/d_math.c:93-155 at f009fd8d).
 *
 *   cc -O1 -I externals/include -o test_extrt_qrsqrt externals/test_extrt_qrsqrt.c <rtdir>/native/obj/extrt.o -lm
 *
 * Linked with the native runtime's object as externals/build.sh builds it. The inputs are every 2^-10 mantissa step of
 * the exponents -40..40 (each `(1 + m/1024 + 1/4096) * 2^e`, inside the step, so the mantissa table's index is m), then
 * 0, -0, -1, 1e-38 (a subnormal), 1e38 and infinity: 82,950 inputs. Each function's outputs over them give the 64-bit
 * FNV-1a hash (over each output's four bytes, lowest first) that a program linking Pd's d_math.c lines, built -O2,
 * printed; the values of `pin` are that program's too, each checked alone so a failure names its input. The image's
 * libpd (built -ffast-math) gives the same qrsqrt hash; its qsqrt differs in the last bit on some inputs (1000 gives
 * 0x41fcfb73 for Pd's source's 0x41fcfb72), as its multiplications are reassociated.
 * Exit 0 when every check holds. */
#include "m_pd.h"
#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#define FNV_START 0xcbf29ce484222325ULL
#define REF_QRSQRT 0x299a087614204490ULL
#define REF_QSQRT 0x119c7fc4f852681bULL
#define REF_INPUTS 82950L

static const struct { float in; uint32_t rsqrt, sqrt; } pin[] = {
    {0x1p+0, 0x3f800000u, 0x3f800000u},
    {0x1p+1, 0x3f3504f3u, 0x3fb504f3u},
    {0x1p-2, 0x40000000u, 0x3f000000u},
    {0x1.8p+1, 0x3f13cd3au, 0x3fddb3d7u},
    {0x1.f4p+9, 0x3d0186e3u, 0x41fcfb72u},
    {0x1.0c6f7ap-20, 0x447a161fu, 0x3a831e08u},
    {0x1.b38fb8p-127, 0x5ebc2f66u, 0x1fa01718u},
    {0x1.2ced32p+126, 0x1fec3008u, 0x5f0ad190u},
    {0x0p+0, 0x5f000000u, 0x00000000u},
    {-0x1p+0, 0x00000000u, 0x00000000u},
    {INFINITY, 0x1fb504f3u, 0x7f800000u},
};

static uint64_t fnv(uint64_t h, float v)
{
    uint32_t w;
    int i;
    memcpy(&w, &v, 4);
    for (i = 0; i < 4; i++)
        h = (h ^ ((w >> (8 * i)) & 0xff)) * 0x100000001b3ULL;
    return h;
}

static uint32_t bits(float v)
{
    uint32_t w;
    memcpy(&w, &v, 4);
    return w;
}

int main(void)
{
    static const float special[] = {0.f, -0.f, -1.f, 1e-38f, 1e38f, INFINITY};
    uint64_t hr = FNV_START, hs = FNV_START;
    long n = 0;
    unsigned int m, k;
    int e, bad = 0;
    for (e = -40; e <= 40; e++)
        for (m = 0; m < 1024; m++, n++)
        {
            float f = ldexpf(1.f + m / 1024.f + 1.f / 4096.f, e);
            hr = fnv(hr, qrsqrt(f));
            hs = fnv(hs, qsqrt(f));
        }
    for (k = 0; k < sizeof special / sizeof special[0]; k++, n++)
    {
        hr = fnv(hr, qrsqrt(special[k]));
        hs = fnv(hs, qsqrt(special[k]));
    }
    if (n != REF_INPUTS || hr != REF_QRSQRT || hs != REF_QSQRT)
    {
        printf("FAIL %ld inputs: qrsqrt hash 0x%016llx (Pd 0x%016llx), qsqrt hash 0x%016llx (Pd 0x%016llx)\n", n,
            (unsigned long long)hr, (unsigned long long)REF_QRSQRT, (unsigned long long)hs,
            (unsigned long long)REF_QSQRT);
        bad++;
    }
    else
        printf("ok %ld inputs: qrsqrt and qsqrt hash as Pd's d_math.c\n", n);
    for (k = 0; k < sizeof pin / sizeof pin[0]; k++)
    {
        uint32_t r = bits(qrsqrt(pin[k].in)), s = bits(qsqrt(pin[k].in));
        if (r != pin[k].rsqrt || s != pin[k].sqrt)
        {
            printf("FAIL %a: qrsqrt 0x%08x (Pd 0x%08x), qsqrt 0x%08x (Pd 0x%08x)\n", pin[k].in, (unsigned)r,
                (unsigned)pin[k].rsqrt, (unsigned)s, (unsigned)pin[k].sqrt);
            bad++;
        }
    }
    printf("test_extrt_qrsqrt: %d failed of %u pinned values and the two hashes\n", bad,
        (unsigned)(sizeof pin / sizeof pin[0]));
    return bad != 0;
}
