/* test_extrt_heap.c: each instance of the externals runtime allocates from its own heap, and from no other.
 *
 *   cc -O1 -I externals/include -o test_extrt_heap externals/test_extrt_heap.c -lm && ./test_extrt_heap
 *
 * The test builds the runtime into itself (`#include "extrt/extrt.c"`, so it can read each instance's heap) and one class
 * of its own, `eat`: a float n allocates n bytes (getbytes) and keeps the block, a bang frees it. It starts the runtime on
 * a block whose heap table holds 512 bytes and makes four instances, each given its heap the way a compiled patch's
 * pdlang_init does (pdlang_ext_heap right before pdlang_ext_new): A and B 256 bytes each of the externals block's heap
 * table (NULL), C a block of its own of 4,096 bytes (a heap of 1 KiB or more), D none. Then:
 *  - A's 200 bytes come from A's heap; its next 100 do not fit A's heap and are dropped with one post naming the class,
 *    although B's heap has room: B's heap is untouched;
 *  - B's 200 bytes come from B's heap, C's 4,000 from C's block;
 *  - D, given no heap, cannot allocate (one post), and none of A's, B's or C's heap serves it;
 *  - A's block freed and asked again is the same block: A's heap is whole again;
 *  - a heap-full drop is a message dropped, not a failure: the block's failures (pdlang_extrt_failed) stay 0.
 * (The block is also the key of the print hook, the ctx's address in a compiled patch.)
 * Exit 0 when every check holds. */
#include "extrt/extrt.c"
#include <stdio.h>

static t_class *eat_class;
typedef struct { t_object o; unsigned char *last; size_t n; } t_eat;

static void eat_float(t_eat *x, t_floatarg f)
{
    unsigned char *p = (unsigned char *)getbytes((size_t)f);
    x->last = p; x->n = (size_t)f;
}
static void eat_bang(t_eat *x) { freebytes(x->last, x->n); x->last = 0; x->n = 0; }
static void *eat_new(void) { return pd_new(eat_class); }
static void eat_setup(void)
{
    eat_class = class_new(gensym("eat"), (t_newmethod)eat_new, 0, sizeof(t_eat), 0, 0);
    class_addfloat(eat_class, (t_method)eat_float);
    class_addbang(eat_class, (t_method)eat_bang);
}

/* the counts of the state: a heap table of 512 bytes (A's and B's heaps), four instances of one class */
static const struct pdlang_ext_counts counts = {512, 512, 1, 1, 4, 1, 1, 1, 64, 1024, 16};
static unsigned char block[16384] __attribute__((aligned(16)));
static unsigned char cblock[4096] __attribute__((aligned(16)));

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

static int eat(int inst, double n)
{
    t_atom a;
    SETFLOAT(&a, (t_float)n);
    return pdlang_ext_call(inst, S_FLOAT, 1, &a);
}
static unsigned char *last(int inst) { return ((t_eat *)S.insts[inst].obj)->last; }
static int within(const unsigned char *p, const unsigned char *base, size_t bytes) { return p >= base && p < base + bytes; }

int main(void)
{
    int a, b, c, d;
    unsigned char *pa, *ha, *hb;
    pdlang_extrt_set_print(block, on_print, 0);
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block), "the runtime starts on the block");
    check(pdlang_ext_setup(block, eat_setup), "eat's setup runs");
    pdlang_ext_heap(block, 0, 256);
    a = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    pdlang_ext_heap(block, 0, 256);
    b = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    pdlang_ext_heap(block, cblock, sizeof cblock);
    c = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    d = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    check(a == 0 && b == 1 && c == 2 && d == 3 && nposts == 0 && pdlang_extrt_failed(block) == 0, "four instances, nothing posted");
    ha = S.insts[a].h.base; hb = S.insts[b].h.base;
    check(ha == S.heap && hb == S.heap + 256 && S.insts[a].h.limit == 256 && S.insts[b].h.limit == 256,
        "A and B: 256 bytes each of the externals block's heap table, one after the other");
    check(S.insts[c].h.base == cblock && S.insts[c].h.limit == sizeof cblock, "C: its own block of 4,096 bytes");
    check(S.insts[d].h.limit == 0, "D: no heap");

    check(eat(a, 200) && within(last(a), ha, 256), "A's 200 bytes come from A's heap");
    pa = last(a);
    check(!eat(a, 100) && last(a) == pa, "A's next 100 bytes do not fit A's heap: the message is dropped, A keeps its block");
    check(nposts == 1 && !strcmp(lines[0], "pdlang: eat heap full (100 bytes requested), message dropped"),
        "one post names the class and the request");
    check(S.insts[b].h.used == 0, "B's heap is untouched by A's request");
    check(eat(b, 200) && within(last(b), hb, 256), "B's 200 bytes come from B's heap");
    check(eat(c, 4000) && within(last(c), cblock, sizeof cblock), "C's 4,000 bytes come from C's block");
    check(!eat(d, 16) && last(d) == 0 && nposts == 2, "D, with no heap, cannot allocate 16 bytes (one post)");
    check(S.insts[a].h.used == 208 && S.insts[b].h.used == 208 && S.insts[c].h.used == 4000,
        "no other instance's heap served D or A's dropped request");
    check(pdlang_ext_call(a, S_BANG, 0, 0) && S.insts[a].h.used == 0, "A frees its block: A's heap is whole");
    check(eat(a, 200) && last(a) == pa, "A asks again and gets the same block");
    check(pdlang_extrt_failed(block) == 0, "a heap-full drop is not a failure: the block's failures stay 0");
    printf("test_extrt_heap: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
