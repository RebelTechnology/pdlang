/* twostub.c: a host of two compiled patches in one program, objects built with --symbol-prefix=a_ and b_ (comdat.sh).
 * It runs a block of each, so the link keeps what both reach, and returns the runtime's failure count. */
#include "pdlang.h"

void a_pdlang_init(void *ctx, double sr);
void a_pdlang_process(void *ctx, float *const *out, int32_t n);
void b_pdlang_init(void *ctx, double sr);
void b_pdlang_process(void *ctx, float *const *out, int32_t n);
/* the runtime's, as a patch header with externals declares it */
int pdlang_ext_failed(void);

static char ca[65536] __attribute__((aligned(16))), cb[65536] __attribute__((aligned(16)));
static float o0[64], o1[64];

void pdlang_host_print(void *c, const char *label, uint32_t ts, const pdlang_atom *atoms, int32_t n)
{
    (void)c;
    (void)label;
    (void)ts;
    (void)atoms;
    (void)n;
}

int main(void)
{
    float *const out[2] = {o0, o1};
    a_pdlang_init(ca, 48000.0);
    a_pdlang_process(ca, out, 64);
    b_pdlang_init(cb, 48000.0);
    b_pdlang_process(cb, out, 64);
    return pdlang_ext_failed();
}
