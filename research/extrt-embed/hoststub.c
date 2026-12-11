/* hoststub.c: a minimal host of one compiled patch, only for a size measurement of a --gc-sections link (arm.sh): it
 * calls the entry points a host calls (pdlang_init, pdlang_process, pdlang_ext_failed), so the link keeps what the
 * patch reaches. PATCH_H is the patch's header (`pdlang -emit-header`). */
#include PATCH_H

static char ctx[65536] __attribute__((aligned(16)));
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
    pdlang_init(ctx, 48000.0);
    pdlang_process(ctx, out, 64);
    return pdlang_ext_failed(ctx);
}
