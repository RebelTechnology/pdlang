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
 *  - a heap-full drop is a message dropped, not a failure: the block's failures (pdlang_extrt_failed) stay 0;
 *  - a smaller size is served in place: A's 240 bytes, its heap holding 16 more, shrink to 100 (`shrink`, resizebytes),
 *    and the tail is free for the next 128;
 *  - a method call is atomic: A's `two 64 200` takes 64 bytes, keeps them in its struct and fails on the 200: the struct
 *    is put back and the 64 bytes freed; `swap 64 300` frees A's block, takes 64 and fails on the 300 (past A's heap):
 *    A keeps its block, its contents too, and the 64 are freed;
 *  - a call that needs the blocks it freed is not undone and its post says so: B's `swap 100 200` gets its 100 bytes only
 *    once B's block is freed, then fails on the 200;
 *  - a block of the getbytes that writes malloc's header (pdlang_ext_hdr_getbytes, a manifest's `getbytes-header`
 *    class) takes libc's realloc and the header freebytes: C's 100 bytes grow to 1,000, keep their contents, and are
 *    freed whole; a block of the plain getbytes given to realloc is still refused with its post, and kept.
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
static void eat_shrink(t_eat *x, t_floatarg f) { x->last = (unsigned char *)resizebytes(x->last, x->n, (size_t)f); x->n = (size_t)f; }
/* two blocks: the first kept in the struct, the second not */
static void eat_two(t_eat *x, t_floatarg f, t_floatarg g)
{
    x->last = (unsigned char *)getbytes((size_t)f); x->n = (size_t)f;
    (void)getbytes((size_t)g);
}
/* the kept block replaced by one of f bytes, then g more */
static void eat_swap(t_eat *x, t_floatarg f, t_floatarg g)
{
    freebytes(x->last, x->n);
    eat_two(x, f, g);
}
/* the getbytes family a manifest's `getbytes-header` class is built with (`-Dgetbytes=pdlang_ext_hdr_getbytes` ...):
 * its blocks take libc's realloc and free, which are the runtime's */
static void eat_hget(t_eat *x, t_floatarg f) { x->last = (unsigned char *)pdlang_ext_hdr_getbytes((size_t)f); x->n = (size_t)f; }
static void eat_hgrow(t_eat *x, t_floatarg f) { x->last = (unsigned char *)pdlang_ext_realloc(x->last, (size_t)f); x->n = (size_t)f; }
static void eat_hfree(t_eat *x) { pdlang_ext_hdr_freebytes(x->last, x->n); x->last = 0; x->n = 0; }
/* libc's realloc of the block, whichever getbytes made it */
static void eat_grow(t_eat *x, t_floatarg f) { x->last = (unsigned char *)pdlang_ext_realloc(x->last, (size_t)f); x->n = (size_t)f; }
static void *eat_new(void) { return pd_new(eat_class); }
static void eat_setup(void)
{
    eat_class = class_new(gensym("eat"), (t_newmethod)eat_new, 0, sizeof(t_eat), 0, 0);
    class_addfloat(eat_class, (t_method)eat_float);
    class_addbang(eat_class, (t_method)eat_bang);
    class_addmethod(eat_class, (t_method)eat_shrink, gensym("shrink"), A_FLOAT, 0);
    class_addmethod(eat_class, (t_method)eat_two, gensym("two"), A_FLOAT, A_FLOAT, 0);
    class_addmethod(eat_class, (t_method)eat_swap, gensym("swap"), A_FLOAT, A_FLOAT, 0);
    class_addmethod(eat_class, (t_method)eat_hget, gensym("hget"), A_FLOAT, 0);
    class_addmethod(eat_class, (t_method)eat_hgrow, gensym("hgrow"), A_FLOAT, 0);
    class_addmethod(eat_class, (t_method)eat_hfree, gensym("hfree"), 0);
    class_addmethod(eat_class, (t_method)eat_grow, gensym("grow"), A_FLOAT, 0);
}

/* the counts of the state: a heap table of 512 bytes (A's and B's heaps), four instances of one class of seven methods */
static const struct pdlang_ext_counts counts = {512, 512, 1, 7, 4, 1, 1, 1, 64, 1024, 16};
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
static int call2(int inst, const char *sel, double f, double g)
{
    t_atom a[2];
    int n = 0;
    SETFLOAT(&a[0], (t_float)f); SETFLOAT(&a[1], (t_float)g);
    if (!strcmp(sel, "shrink")) n = 1; else n = 2;
    return pdlang_ext_call(inst, pdlang_ext_method_index(inst, sel), n, a);
}
/* a method of one float (n 1) or none (n 0) */
static int call1(int inst, const char *sel, int n, double f)
{
    t_atom a;
    SETFLOAT(&a, (t_float)f);
    return pdlang_ext_call(inst, pdlang_ext_method_index(inst, sel), n, &a);
}
static unsigned char *last(int inst) { return ((t_eat *)S.insts[inst].obj)->last; }
static size_t kept(int inst) { return ((t_eat *)S.insts[inst].obj)->n; }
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

    check(pdlang_ext_call(a, S_BANG, 0, 0) && eat(a, 240) && last(a) == ha && S.insts[a].h.used == 240, "A takes 240 bytes");
    check(call2(a, "shrink", 100, 0) && last(a) == ha && kept(a) == 100 && S.insts[a].h.used == 112,
        "A's block shrinks to 100 bytes in place, its heap holding 16 bytes more: the tail is free");
    check(pdlang_ext_call(a, S_BANG, 0, 0) && eat(a, 100) && last(a) == ha && S.insts[a].h.used == 112, "A takes 100 bytes");
    check(!call2(a, "two", 64, 200) && last(a) == ha && kept(a) == 100 && S.insts[a].h.used == 112,
        "two 64 200 fails on its second allocation: A's struct is put back and its first block freed");
    memset(ha, 0xab, 100);
    check(!call2(a, "swap", 64, 300) && last(a) == ha && kept(a) == 100 && S.insts[a].h.used == 112 && ha[0] == 0xab && ha[99] == 0xab,
        "swap 64 300 frees A's block and fails: A keeps its block and its contents, the 64 bytes are freed");
    check(nposts == 2, "A posted its heap once");
    check(!call2(b, "swap", 100, 200) && last(b) == hb && kept(b) == 100 && S.insts[b].h.used == 112 && nposts == 3 &&
        !strcmp(lines[2], "pdlang: eat heap full (200 bytes requested), message dropped (not undone: the call needed the blocks it freed)"),
        "B's swap 100 200 needs the block it frees: the call is not undone, and its post says so");
    check(pdlang_extrt_failed(block) == 0, "a heap-full drop is not a failure: the block's failures stay 0");

    check(pdlang_ext_call(c, S_BANG, 0, 0) && S.insts[c].h.used == 0, "C frees its block: C's heap is whole");
    check(call1(c, "hget", 1, 100) && within(last(c), cblock, sizeof cblock) && S.insts[c].h.used == 128 &&
        ((size_t *)(last(c) - UNIT))[1] == ALLOC_MARK, "a header getbytes of 100 bytes takes 128: the block and malloc's header");
    memset(last(c), 0xcd, 100);
    check(call1(c, "hgrow", 1, 1000) && within(last(c), cblock, sizeof cblock) && last(c)[0] == 0xcd && last(c)[99] == 0xcd &&
        last(c)[100] == 0 && nposts == 3, "libc's realloc of a header getbytes block grows it, its contents kept, nothing posted");
    check(call1(c, "hfree", 0, 0) && S.insts[c].h.used == 0 && nposts == 3, "the header freebytes of the grown block frees it whole");
    check(eat(c, 100) && !call1(c, "grow", 1, 200) && S.insts[c].h.used == 112 && nposts == 4 &&
        !strcmp(lines[3], "pdlang: eat: realloc of a block malloc did not make, call abandoned"),
        "libc's realloc of a headerless getbytes block is still refused, with its post, and the block kept");
    printf("test_extrt_heap: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
