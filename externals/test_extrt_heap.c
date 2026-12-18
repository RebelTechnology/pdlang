/* test_extrt_heap.c: the instances of one externals runtime's state share one heap, the one its start is given.
 *
 *   cc -O1 -I externals/include -o test_extrt_heap externals/test_extrt_heap.c -lm && ./test_extrt_heap
 *
 * The test builds the runtime into itself (`#include "extrt/extrt.c"`, so it can read the state's heap) and one class of
 * its own, `eat`: a float n allocates n bytes (getbytes) and keeps the block, a bang frees it. It starts the runtime on
 * a block of the host's with a heap of 1,024 bytes placed apart (the count `heap_bytes`, the least the patch needs, is
 * 1,024 too), as a compiled patch's pdlang_init_blocks gives the host's heap, and makes three instances, A, B and C.
 * Then:
 *  - A's 200 bytes and B's 200 come from the one heap, B's right after A's; C's 600 take the rest;
 *  - A's next 100 bytes do not fit: the message is dropped with one post naming the class, A keeps its block, and the
 *    heap's stats read 1,024 bytes, all in use, a peak of 1,024, one refused allocation and one dropped call;
 *  - a heap-full drop is a message dropped, not a failure: the block's failures (pdlang_extrt_failed) stay 0;
 *  - C frees its block and A's freed block asked again is the same block: the heap is first fit across instances;
 *  - a smaller size is served in place: A's 192 bytes shrink to 100 (`shrink`, resizebytes), and the tail is free for
 *    C's next 80;
 *  - a method call is atomic: A's `two 64 2000` takes 64 bytes, keeps them in its struct and fails on the 2,000 (past
 *    the heap): the struct is put back and the 64 bytes freed; `swap 64 2000` frees A's block, takes 64 and fails: A
 *    keeps its block, its contents too, and the 64 are freed; each counted as refused and dropped;
 *  - a call that needs the blocks it freed is not undone and its post says so: B's `swap 700 300` gets its 700 bytes
 *    only once B's block is freed, then fails on the 300; B is inert from then on (a later call runs nothing), one
 *    failure of the block;
 *  - a block of the getbytes that writes malloc's header (pdlang_ext_hdr_getbytes, a manifest's `getbytes-header`
 *    class) takes libc's realloc and the header freebytes: C's 100 bytes grow to 1,000 in place, keep their contents,
 *    and are freed whole; a block of the plain getbytes given to realloc is still refused with its post, and kept;
 *  - the stats of a block no start laid out are zeros, and the call returns 0.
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

#define HEAP 1024
/* the counts of the state: a heap of HEAP bytes the least the boxes need, three instances of one class of nine methods */
static const struct pdlang_ext_counts counts = {HEAP, 512, 1, 9, 3, 1, 1, 1, 64, 1024, 16};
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
static int within(const unsigned char *p) { return p >= heap && p < heap + HEAP; }
/* the block's heap stats are these five */
static int stats_are(unsigned size, unsigned in_use, unsigned peak, unsigned failed, unsigned dropped)
{
    struct pdlang_heap_stats st;
    int r = pdlang_extrt_heap_stats(block, &st);
    printf("stats: size %u in_use %u peak %u failed %u dropped %u (returned %d)\n", st.size, st.in_use, st.peak, st.failed,
        st.dropped, r);
    return r == 1 && st.size == size && st.in_use == in_use && st.peak == peak && st.failed == failed && st.dropped == dropped;
}

int main(void)
{
    int a, b, c;
    unsigned char *pa;
    static unsigned char never[256] __attribute__((aligned(16)));
    struct pdlang_heap_stats st;
    pdlang_extrt_set_print(block, on_print, 0);
    memset(&st, 0xff, sizeof st);
    check(pdlang_extrt_heap_stats(never, &st) == 0 && st.size == 0 && st.in_use == 0 && st.peak == 0 && st.failed == 0 &&
        st.dropped == 0, "the stats of a block no start laid out: zeros, and 0 returned");
    check(extrt_block_bytes(&counts) <= sizeof block, "the test's block holds extrt_block_bytes of its counts");
    check(pdlang_ext_start_block(block, extrt_block_bytes(&counts), &counts, 48000, block, heap, sizeof heap),
        "the runtime starts on the block with its heap");
    check(pdlang_ext_setup(block, eat_setup), "eat's setup runs");
    a = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    b = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    c = pdlang_ext_new_floats(block, "eat", 0, 0, "c", "");
    check(a == 0 && b == 1 && c == 2 && nposts == 0 && pdlang_extrt_failed(block) == 0, "three instances, nothing posted");
    check(S.h.base == heap && S.h.limit == HEAP && stats_are(HEAP, 0, 0, 0, 0), "the state's one heap is the one given");

    check(eat(a, 200) && last(a) == heap, "A's 200 bytes come from the heap");
    pa = last(a);
    check(eat(b, 200) && last(b) == pa + 208 && S.h.used == 416, "B's 200 bytes come from the same heap, right after A's");
    check(eat(c, 600) && last(c) == pa + 416 && S.h.used == HEAP, "C's 600 bytes take the rest");
    check(!eat(a, 100) && last(a) == pa, "A's next 100 bytes do not fit: the message is dropped, A keeps its block");
    check(nposts == 1 && !strcmp(lines[0], "pdlang: eat heap full (100 bytes requested), message dropped"),
        "one post names the class and the request");
    check(stats_are(HEAP, HEAP, HEAP, 1, 1), "the stats after the refused allocation: the heap full, one refused, one dropped");
    check(pdlang_extrt_failed(block) == 0, "a heap-full drop is not a failure: the block's failures stay 0");
    check(pdlang_ext_call(c, S_BANG, 0, 0) && pdlang_ext_call(a, S_BANG, 0, 0) && S.h.used == 208, "C and A free their blocks");
    check(eat(a, 200) && last(a) == pa && S.h.used == 416, "A asks again and gets the same block: first fit across instances");

    check(pdlang_ext_call(a, S_BANG, 0, 0) && eat(a, 192) && last(a) == pa && S.h.used == 400, "A takes 192 bytes");
    check(call2(a, "shrink", 100, 0) && last(a) == pa && kept(a) == 100 && S.h.used == 320,
        "A's block shrinks to 100 bytes in place: its tail is free");
    check(eat(c, 80) && last(c) == pa + 112 && S.h.used == 400, "C's 80 bytes come from A's freed tail");
    check(pdlang_ext_call(c, S_BANG, 0, 0) && S.h.used == 320, "C frees them");
    check(!call2(a, "two", 64, 2000) && last(a) == pa && kept(a) == 100 && S.h.used == 320,
        "two 64 2000 fails on its second allocation: A's struct is put back and its first block freed");
    memset(pa, 0xab, 100);
    check(!call2(a, "swap", 64, 2000) && last(a) == pa && kept(a) == 100 && S.h.used == 320 && pa[0] == 0xab && pa[99] == 0xab,
        "swap 64 2000 frees A's block and fails: A keeps its block and its contents, the 64 bytes are freed");
    check(nposts == 1, "A posted its heap once");
    check(stats_are(HEAP, 320, HEAP, 3, 3), "each dropped call is counted, refused and dropped");
    check(!call2(b, "swap", 700, 300) && last(b) == pa + 112 && kept(b) == 700 && S.h.used == 816 && nposts == 2 &&
        !strcmp(lines[1], "pdlang: eat heap full (300 bytes requested), message dropped (not undone: the call needed the blocks it freed)"
            "; the instance is inert from now on"),
        "B's swap 700 300 needs the block it frees: the call is not undone, and its post says so and that B is inert");
    check(pdlang_extrt_inert(block, b) && pdlang_extrt_failed(block) == 1, "B is inert, one failure of the block");
    check(!pdlang_ext_call(b, S_BANG, 0, 0) && last(b) == pa + 112 && S.h.used == 816 && nposts == 2,
        "a call of the inert B runs nothing: its block stays, nothing posted");
    /* no call frees the inert B's block: the test gives it back, so the heap is A's alone again */
    freebytes(last(b), kept(b));

    check(pdlang_ext_call(a, S_BANG, 0, 0) && S.h.used == 0, "A frees its block: the heap is empty");
    check(call1(c, "hget", 1, 100) && last(c) == heap + UNIT && S.h.used == 128 && ((size_t *)(last(c) - UNIT))[1] == ALLOC_MARK,
        "a header getbytes of 100 bytes takes 128: the block and malloc's header");
    memset(last(c), 0xcd, 100);
    check(call1(c, "hgrow", 1, 1000) && last(c) == heap + UNIT && last(c)[0] == 0xcd && last(c)[99] == 0xcd && last(c)[100] == 0 &&
        nposts == 2, "libc's realloc of a header getbytes block grows it in place, its contents kept, nothing posted");
    check(call1(c, "hfree", 0, 0) && S.h.used == 0 && nposts == 2, "the header freebytes of the grown block frees it whole");
    check(eat(c, 100) && within(last(c)) && !call1(c, "grow", 1, 200) && S.h.used == 112 && nposts == 3 &&
        !strcmp(lines[2], "pdlang: eat: realloc of a block malloc did not make, call abandoned"),
        "libc's realloc of a headerless getbytes block is still refused, with its post, and the block kept");
    printf("test_extrt_heap: %s (%d failed)\n", fails ? "FAIL" : "PASS", fails);
    return fails != 0;
}
