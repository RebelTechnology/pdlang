/* test_extrt_inert.c: a call the heap drops and the runtime cannot undo leaves the instance inert.
 *
 *   cc -O1 -I externals/include -o test_extrt_inert externals/test_extrt_inert.c -lm && ./test_extrt_inert
 *
 * The test builds the runtime into itself (`#include "extrt/extrt.c"`, so it can read the state) and one class of its
 * own, `leak~`, whose struct passes the 256 bytes the runtime's record of a method call copies: so a dropped call of it
 * is never undone. Its `arm n` marks the instance armed, then takes a block of n floats for the pointer it reads, as
 * ELSE's envgen~ does with a sustain point (`x_release`, then `x_av_rel = getbytes(...)`): a dropped `arm` leaves the
 * mark set and the pointer unset. `parm n` asks perform to do the same once, on its next block; perform writes the
 * block's first value, the armed block's first float or 1, to its signal outlet, and counts its blocks. It starts the
 * runtime with a heap of 1,024 bytes and makes two instances, A and B. Then:
 *  - A's `arm 100` takes 400 bytes and runs; A's `arm 200` (800 bytes) does not fit: the message is dropped with one
 *    post saying it is not undone and that A is inert from now on; A is inert and the block counts one failure;
 *  - a later call of A runs nothing and posts nothing (`arm 1` returns 0, the heap stays as it was), and A's perform
 *    runs nothing: its output is zero, its block count unchanged;
 *  - B's perform runs (its output 1); B's `parm 200` (800 bytes, past the 624 A leaves free) fails in its next perform,
 *    which no record undoes:
 *    one post (`tick skipped`, then that B is inert), B inert, its output zero, a second failure, and its next perform
 *    runs nothing.
 * Exit 0 when every check holds. */
#include "extrt/extrt.c"
#include <stdio.h>

static t_class *leak_class;
typedef struct {
    t_object o;
    char pad[300];
    int armed, want, blocks;
    t_float *rel;
} t_leak;

static void leak_take(t_leak *x, int n)
{
    x->armed = 1;
    x->rel = (t_float *)getbytes((size_t)n * sizeof(t_float));
    x->rel[0] = 0.5f;
}
static void leak_arm(t_leak *x, t_floatarg f) { leak_take(x, (int)f); }
static void leak_parm(t_leak *x, t_floatarg f) { x->want = (int)f; }
static t_int *leak_perform(t_int *w)
{
    t_leak *x = (t_leak *)w[1];
    t_sample *out = (t_sample *)w[2];
    int i;
    if (x->want) {
        int n = x->want;
        x->want = 0;
        leak_take(x, n);
    }
    for (i = 0; i < 64; i++) out[i] = x->armed ? x->rel[0] : 1;
    x->blocks++;
    return w + 3;
}
static void leak_dsp(t_leak *x, t_signal **sp) { dsp_add(leak_perform, 2, x, sp[0]->s_vec); }
static void *leak_new(void)
{
    t_leak *x = (t_leak *)pd_new(leak_class);
    outlet_new(&x->o, &s_signal);
    return x;
}
static void leak_setup(void)
{
    leak_class = class_new(gensym("leak~"), (t_newmethod)leak_new, 0, sizeof(t_leak), 0, 0);
    class_addmethod(leak_class, (t_method)leak_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(leak_class, (t_method)leak_arm, gensym("arm"), A_FLOAT, 0);
    class_addmethod(leak_class, (t_method)leak_parm, gensym("parm"), A_FLOAT, 0);
}

#define HEAP 1024
/* the counts of the state: a heap of HEAP bytes, two instances of one class of three methods, one signal let each */
static const struct pdlang_ext_counts counts = {HEAP, 1024, 1, 3, 2, 2, 1, 1, 64, 1024, 16};
static unsigned char block[16384] __attribute__((aligned(16)));
static unsigned char heap[HEAP] __attribute__((aligned(16)));

static char lines[8][256];
static int nposts, fails;
static void on_print(void *ud, int level, const char *line)
{
    (void)ud; (void)level;
    printf("post: %s\n", line);
    if (nposts < 8) snprintf(lines[nposts], sizeof lines[0], "%s", line);
    nposts++;
}
static void check(int ok, const char *what) { printf("%s: %s\n", ok ? "ok" : "FAIL", what); if (!ok) fails++; }

static int call1(int inst, const char *sel, double f)
{
    t_atom a;
    SETFLOAT(&a, (t_float)f);
    return pdlang_ext_call(inst, pdlang_ext_method_index(inst, sel), 1, &a);
}
static t_leak *obj(int inst) { return (t_leak *)S.insts[inst].obj; }
/* every sample of the block `v` is `x` */
static int all(const t_sample *v, t_sample x)
{
    int i;
    for (i = 0; i < 64; i++)
        if (v[i] != x) return 0;
    return 1;
}

int main(void)
{
    static t_sample va[64], vb[64];
    t_sample *pa = va, *pb = vb;
    int a, b, i;
    unsigned used;
    pdlang_extrt_set_print(block, on_print, 0);
    check(sizeof(t_leak) > ATOMIC_COPY, "the class's struct passes the runtime's record of a method call");
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap),
        "the runtime starts on the block with its heap");
    check(pdlang_ext_setup(block, leak_setup), "leak~'s setup runs");
    a = pdlang_ext_new_floats(block, "leak~", 0, 0, "c", "s");
    b = pdlang_ext_new_floats(block, "leak~", 0, 0, "c", "s");
    check(a == 0 && b == 1 && nposts == 0 && pdlang_extrt_failed(block) == 0, "two instances, nothing posted");
    check(pdlang_ext_dsp(block, a, &pa, 1) && pdlang_ext_dsp(block, b, &pb, 1), "both dsp methods run");

    check(call1(a, "arm", 100) && obj(a)->armed && obj(a)->rel && S.h.used == 400, "A's arm 100 takes 400 bytes and runs");
    pdlang_ext_perform(block, a);
    check(all(va, 0.5f) && obj(a)->blocks == 1, "A's perform reads its armed block");
    check(!call1(a, "arm", 200) && nposts == 1 &&
        !strcmp(lines[0], "pdlang: leak~ heap full (800 bytes requested), message dropped (not undone: the object passes 256 "
            "bytes); the instance is inert from now on"),
        "A's arm 200 does not fit: dropped, not undone, one post saying A is inert");
    check(pdlang_extrt_inert(block, a) && pdlang_extrt_failed(block) == 1, "A is inert, one failure of the block");
    used = S.h.used;
    check(!call1(a, "arm", 1) && S.h.used == used && nposts == 1, "a later call of A runs nothing and posts nothing");
    for (i = 0; i < 64; i++) va[i] = 7;
    pdlang_ext_perform(block, a);
    check(all(va, 0) && obj(a)->blocks == 1, "A's perform runs nothing: its output is zero");

    pdlang_ext_perform(block, b);
    check(all(vb, 1) && obj(b)->blocks == 1 && !pdlang_extrt_inert(block, b), "B's perform runs");
    check(call1(b, "parm", 200), "B's parm 200 runs: it allocates nothing");
    pdlang_ext_perform(block, b);
    check(nposts == 2 &&
        !strcmp(lines[1], "pdlang: leak~ heap full (800 bytes requested), tick skipped; the instance is inert from now on"),
        "B's perform fails on its 800 bytes: one post saying B is inert");
    check(pdlang_extrt_inert(block, b) && pdlang_extrt_failed(block) == 2 && all(vb, 0) && obj(b)->blocks == 1,
        "B is inert, its output zero, a second failure of the block");
    for (i = 0; i < 64; i++) vb[i] = 7;
    pdlang_ext_perform(block, b);
    check(all(vb, 0) && obj(b)->blocks == 1 && nposts == 2, "B's next perform runs nothing and posts nothing");
    printf("test_extrt_inert: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
