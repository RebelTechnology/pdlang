/* ext_descgen_driver.c: the host program the descriptor generator and its test run an external through.
 * It links externals/extrt/extrt.c (built with -DEXTRT_DESCRIBE) and one external's C, and reads a script on stdin,
 * one command per line, printing one tab-separated line per result:
 *
 *   reset SR BLK HEAPBYTES      fresh runtime (defaults 48000 64 0 = the whole heap)
 *   fft N                       give the runtime FFT tables for transforms of up to N points (pdlang_ext_fft_points), as
 *                               a compiled patch does before its constructors: right after a `reset`, whose heap limit
 *                               (when not 0) grows by the tables' bytes; `fft ok` / `fft failed`. The `heap_hi` and
 *                               `heap_peak` lines of a `describe` leave the tables out, so they measure the class alone
 *   setup                       run the external's *_setup functions (the build's -DDRV_SETUPS list); their posts print as
 *                               `setuppost LEVEL TEXT`
 *   table NAME [V...]           register the table NAME of the cells V (pdlang_ext_table), as a compiled patch registers
 *                               a table its externals name; `table ok` / `table failed`. The cells live until the next
 *                               `reset`, which also drops the runtime's tables; the driver holds MAXT tables of MAXB cells
 *   mark                        prints `mark`: a script puts it between commands to tell their rows apart (the
 *                               emits of a `tick` from those of the `msg` after it)
 *   new CLASS [ATOM...]         create an instance (a number is a float atom, anything else a symbol); `new inst=N` / `new failed`.
 *                               CLASS is a class's name or a creator's (class_addcreator).
 *                               Each signal inlet the constructor gave a float (`pd_float` on it) starts as a constant input of
 *                               that value, until an `in` line replaces it; any other starts at zero
 *   newlets INLETS CLASS [ATOM...]  create an instance as a compiled patch does, passing the let kinds INLETS (`sks`: a
 *                               `k` is a signal inlet nothing reaches, which the externals runtime fills with the inlet's scalar); every
 *                               input starts at zero
 *   dsp N [inplace]            give instance N its signal vectors and run its dsp method; `dsp ok` / `dsp failed`.
 *                               `inplace` makes output 0 share input 0's vector, as Pd does when the input signal has no
 *                               other reader (an unconnected inlet's scalar vector): a class that writes its result into
 *                               its first signal vector (click~) only works so
 *   in N K const V | ramp A B | list V... | gen A W OFF SEED NAMP | zero      the input signal K of instance N, every tick
 *   tick N COUNT [all]          COUNT blocks: fill inputs, perform, then run the clocks due at the next block start;
 *                               prints `out N K v...` for the last block (every block with `all`)
 *   msg N INLET SEL [ATOM...]   a message to an inlet; `msg ok` / `msg failed`
 *   call N SEL [ATOM...]        the method SEL called on instance N itself, not through an inlet, as Pd's canvas sends
 *                               `loadbang` to a box (`pd_vmess` in canvas_loadbangsubpatches, canvas_closebang): a class
 *                               with no inlet (CLASS_NOINLET) takes it too; `call ok` / `call failed` (also for a
 *                               selector the class has no method for)
 *   describe N                  the runtime's description of instance N, each line prefixed `d`
 *   clocks MS                   run every clock due by MS milliseconds
 * The runtime's posts print as `post LEVEL TEXT` (a setup's as `setuppost`), an outlet call as `emit inst outlet mode selector atoms...`
 * (a float `%.9g`, a symbol its name; with the option `-t` each atom typed, `f:<value>` / `s:<name>`, and an atom of
 * another type `?:`, so the `outshapes` measurement tells the symbol `1` from the float). The driver
 * keeps the signal vectors and inputs of MAXI instances, MAXV vectors each: an instance `new` makes past them prints an
 * `error` line after its `new inst=N`, and `dsp`, `in` and `tick` on it (or on more vectors) print one and do nothing. */
#include "m_pd.h"
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <math.h>

#ifndef DRV_SETUPS
#define DRV_SETUPS
#endif
#define X(f) void f(void);
DRV_SETUPS
#undef X

typedef void (*print_fn)(void *, int, const char *);
typedef void (*out_fn)(void *, int, int, int, t_symbol *, int, t_atom *);
void pdlang_ext_hooks(print_fn, out_fn, void *);
void pdlang_ext_reset(t_float, int, size_t);
int pdlang_ext_setup(void (*)(void));
int pdlang_ext_new(const char *, int, t_atom *, const char *, const char *);
int pdlang_ext_dsp(int, t_sample *const *, int);
void pdlang_ext_perform(int);
int pdlang_ext_send(int, int, const char *, int, t_atom *);
int pdlang_ext_method_index(int, const char *);
int pdlang_ext_call(int, int, int, t_atom *);
void pdlang_ext_set_time(double);
int pdlang_ext_run_clocks(double);
int pdlang_ext_describe(int, char *, size_t);
size_t pdlang_ext_fft_bytes(int);
int pdlang_ext_fft_points(int);
int pdlang_ext_table(const char *, const float *, int);

#define MAXI 16
#define MAXV 128 /* the runtime's 64 inlets and 64 outlets */
#define MAXB 512
static t_sample bufs[MAXI][MAXV][MAXB];
static t_sample *vecs[MAXI][MAXV];
struct gen { char kind; double a, b, off, namp; unsigned seed; long n; float list[MAXB]; int nlist; };
static struct gen gens[MAXI][MAXV];
static int nin[MAXI], nout[MAXI], blk = 64;
/* the cells of the tables `table` registered since the last `reset` (the runtime reads them in place where a t_word is
 * a float, and copies them otherwise) */
#define MAXT 8
static float tcells[MAXT][MAXB];
static int ntables;
static double sr = 48000, now_ms;
/* the last `reset`'s heap limit, and the bytes the FFT tables took from the heap since (the first block taken, at the
 * heap's start, so the class's high-water marks are the runtime's less these) */
static size_t heap_limit, fft_taken;

/* a `describe` line of the runtime's: its heap high-water marks without the FFT tables */
static void print_described(const char *p)
{
    unsigned long v;
    if (fft_taken && (sscanf(p, "heap_hi %lu", &v) == 1 || sscanf(p, "heap_peak %lu", &v) == 1)) {
        printf("d\t%.*s %lu\n", (int)strcspn(p, " "), p, v >= fft_taken ? v - (unsigned long)fft_taken : 0);
        return;
    }
    printf("d\t%s\n", p);
}

/* An instance index the driver's tables (MAXI instances of MAXV signal vectors) do not hold: one `error` line, and the
 * command that named it does nothing with them */
static int past_tables(int n, int k)
{
    if (n >= 0 && n < MAXI && k >= 0 && k <= MAXV) return 0;
    printf("error\tinstance %d with %d signal vectors is past the driver's tables (%d instances of %d vectors)\n", n, k, MAXI, MAXV);
    return 1;
}

/* a post made while `setup` runs is a `setuppost` row: libpd's start-up print hook drops the posts of the classes'
 * setups (docs/DESIGN-externals.md 1.6), so a measurement that reads the class's `post` rows does not see them */
static int in_setup;
/* `-t`: an emit row's atoms typed */
static int typed;
static void on_print(void *ud, int level, const char *line)
{
    (void)ud;
    printf("%s\t%d\t%s\n", in_setup ? "setuppost" : "post", level, line);
}
static void on_out(void *ud, int inst, int outlet, int mode, t_symbol *sel, int argc, t_atom *argv)
{
    int i;
    (void)ud;
    printf("emit\t%d\t%d\t%d\t%s", inst, outlet, mode, sel->s_name);
    for (i = 0; i < argc; i++) {
        if (argv[i].a_type == A_FLOAT) printf(typed ? "\tf:%.9g" : "\t%.9g", (double)argv[i].a_w.w_float);
        else if (argv[i].a_type == A_SYMBOL) printf(typed ? "\ts:%s" : "\t%s", argv[i].a_w.w_symbol->s_name);
        else if (typed) printf("\t?:");
    }
    printf("\n");
}

static void fill(int n, int k)
{
    struct gen *g = &gens[n][k];
    t_sample *v = vecs[n][k];
    int i;
    for (i = 0; i < blk; i++, g->n++) {
        switch (g->kind) {
        case 'c': v[i] = (t_sample)g->a; break;
        case 'r': v[i] = (t_sample)(g->a + g->b * i); break;
        case 'l': v[i] = i < g->nlist ? g->list[i] : 0; break;
        case 'g': {
            float noise = 0;
            if (g->namp != 0) { g->seed = g->seed * 1664525u + 1013904223u; noise = (g->seed >> 8) / 8388608.0f - 1.0f; }
            v[i] = (float)g->off + (float)g->a * sinf((float)g->b * (float)g->n) + (float)g->namp * noise;
            break;
        }
        default: v[i] = 0;
        }
    }
}

static int count_s(const char *line, const char *key)
{
    const char *p = strstr(line, key);
    int n = 0;
    if (!p) return 0;
    for (p += strlen(key); *p && *p != '\n'; p++) if (p[-1] == ' ' && *p == 's' && (p[1] == ' ' || p[1] == '\n' || !p[1])) n++;
    return n;
}

static int atoms(char *rest, t_atom *a)
{
    int n = 0;
    char *tok;
    while (n < 64 && (tok = strtok(rest, " \t\n"))) {
        char *end;
        double f = strtod(tok, &end);
        rest = 0;
        if (*end == 0) SETFLOAT(&a[n], (t_float)f); else SETSYMBOL(&a[n], gensym(tok));
        n++;
    }
    return n;
}

int main(int argc, char **argv)
{
    char line[4096], text[4096];
    typed = argc > 1 && !strcmp(argv[1], "-t");
    pdlang_ext_hooks(on_print, on_out, 0);
    pdlang_ext_reset((t_float)sr, blk, 0);
    while (fgets(line, sizeof line, stdin)) {
        char *cmd = strtok(line, " \t\n"), *a1, *a2, *rest;
        t_atom at[64];
        int n, k;
        if (!cmd || cmd[0] == '#') continue;
        if (!strcmp(cmd, "reset")) {
            double h = 0;
            if ((a1 = strtok(0, " \t\n"))) sr = atof(a1);
            if ((a1 = strtok(0, " \t\n"))) blk = atoi(a1);
            if ((a1 = strtok(0, " \t\n"))) h = atof(a1);
            if (blk < 1 || blk > MAXB) blk = 64;
            heap_limit = (size_t)h;
            fft_taken = 0;
            pdlang_ext_reset((t_float)sr, blk, heap_limit);
            memset(gens, 0, sizeof gens);
            now_ms = 0;
            ntables = 0;
        } else if (!strcmp(cmd, "table")) {
            char *name = strtok(0, " \t\n");
            int m = 0;
            if (!name || ntables >= MAXT) { printf("table\tfailed\n"); continue; }
            while ((a1 = strtok(0, " \t\n")) && m < MAXB) tcells[ntables][m++] = (float)atof(a1);
            printf("table\t%s\n", pdlang_ext_table(name, tcells[ntables], m) ? "ok" : "failed");
            ntables++;
        } else if (!strcmp(cmd, "fft")) {
            int points = (a1 = strtok(0, " \t\n")) ? atoi(a1) : 0;
            size_t bytes = pdlang_ext_fft_bytes(points);
            if (heap_limit && bytes != (size_t)-1) pdlang_ext_reset((t_float)sr, blk, heap_limit + bytes);
            if (pdlang_ext_fft_points(points)) {
                fft_taken = bytes;
                printf("fft\tok\n");
            } else printf("fft\tfailed\n");
        } else if (!strcmp(cmd, "setup")) {
            in_setup = 1;
#define X(f) pdlang_ext_setup(f);
            DRV_SETUPS
#undef X
            in_setup = 0;
        } else if (!strcmp(cmd, "mark")) {
            printf("mark\n");
        } else if (!strcmp(cmd, "newlets")) {
            char *lets = strtok(0, " \t\n"), *cls = strtok(0, " \t\n");
            rest = strtok(0, "\n");
            n = rest ? atoms(rest, at) : 0;
            k = pdlang_ext_new(cls, n, at, lets, 0);
            if (k < 0) printf("new\tfailed\n");
            else {
                printf("new\tinst=%d\n", k);
                if (!past_tables(k, 0) && pdlang_ext_describe(k, text, sizeof text) > 0) {
                    nin[k] = count_s(text, "\ninlets");
                    nout[k] = count_s(text, "\noutlets");
                }
                memset(gens[k], 0, sizeof gens[k]);
            }
        } else if (!strcmp(cmd, "new")) {
            char *cls = strtok(0, " \t\n");
            rest = strtok(0, "\n");
            n = rest ? atoms(rest, at) : 0;
            k = pdlang_ext_new(cls, n, at, 0, 0);
            if (k < 0) printf("new\tfailed\n");
            else {
                printf("new\tinst=%d\n", k);
                if (!past_tables(k, 0) && pdlang_ext_describe(k, text, sizeof text) > 0) {
                    const char *p;
                    nin[k] = count_s(text, "\ninlets");
                    nout[k] = count_s(text, "\noutlets");
                    /* an unconnected signal inlet reads the scalar the constructor gave it, as Pd's does */
                    memset(gens[k], 0, sizeof gens[k]);
                    for (p = text; (p = strstr(p, "\ninlet_scalar ")); p += 14) {
                        int j;
                        double v;
                        if (sscanf(p + 14, "%d %lf", &j, &v) == 2 && j >= 0 && j < MAXV) { gens[k][j].kind = 'c'; gens[k][j].a = v; }
                    }
                }
            }
        } else if (!strcmp(cmd, "dsp")) {
            int i, m;
            n = atoi(strtok(0, " \t\n"));
            if (past_tables(n, 0) || past_tables(n, nin[n] + nout[n])) continue;
            m = nin[n] + nout[n];
            for (i = 0; i < m; i++) vecs[n][i] = bufs[n][i];
            if ((a1 = strtok(0, " \t\n")) && !strcmp(a1, "inplace") && nin[n] && nout[n]) vecs[n][nin[n]] = vecs[n][0];
            printf("dsp\t%s\n", pdlang_ext_dsp(n, vecs[n], m) ? "ok" : "failed");
        } else if (!strcmp(cmd, "in")) {
            struct gen *g;
            n = atoi(strtok(0, " \t\n"));
            k = atoi(strtok(0, " \t\n"));
            if (past_tables(n, k + 1)) continue;
            g = &gens[n][k];
            memset(g, 0, sizeof *g);
            a1 = strtok(0, " \t\n");
            g->kind = a1[0] == 'z' ? 'z' : a1[0];
            if (g->kind == 'l') {
                while ((a2 = strtok(0, " \t\n")) && g->nlist < MAXB) g->list[g->nlist++] = (float)atof(a2);
            } else {
                double v[5] = {0, 0, 0, 0, 0};
                int i;
                for (i = 0; i < 5 && (a2 = strtok(0, " \t\n")); i++) v[i] = atof(a2);
                if (g->kind == 'g') { g->a = v[0]; g->b = v[1]; g->off = v[2]; g->seed = (unsigned)v[3]; g->namp = v[4]; }
                else { g->a = v[0]; g->b = v[1]; }
            }
        } else if (!strcmp(cmd, "tick")) {
            int i, count, all;
            n = atoi(strtok(0, " \t\n"));
            count = atoi(strtok(0, " \t\n"));
            all = (a1 = strtok(0, " \t\n")) && !strcmp(a1, "all");
            if (past_tables(n, 0) || past_tables(n, nin[n] + nout[n])) continue;
            for (i = 0; i < count; i++) {
                int j;
                for (j = 0; j < nin[n]; j++) fill(n, j);
                pdlang_ext_set_time(now_ms);
                pdlang_ext_perform(n);
                now_ms += 1000.0 * blk / sr;
                pdlang_ext_set_time(now_ms);
                pdlang_ext_run_clocks(now_ms);
                if (all || i == count - 1)
                    for (j = 0; j < nout[n]; j++) {
                        int s;
                        printf("out\t%d\t%d", n, j);
                        for (s = 0; s < blk; s++) printf("\t%.9g", (double)vecs[n][nin[n] + j][s]);
                        printf("\n");
                    }
            }
        } else if (!strcmp(cmd, "msg")) {
            char *sel;
            n = atoi(strtok(0, " \t\n"));
            k = atoi(strtok(0, " \t\n"));
            sel = strtok(0, " \t\n");
            rest = strtok(0, "\n");
            printf("msg\t%s\n", pdlang_ext_send(n, k, sel, rest ? atoms(rest, at) : 0, at) ? "ok" : "failed");
        } else if (!strcmp(cmd, "call")) {
            char *sel;
            n = atoi(strtok(0, " \t\n"));
            sel = strtok(0, " \t\n");
            rest = strtok(0, "\n");
            k = rest ? atoms(rest, at) : 0;
            printf("call\t%s\n", sel && pdlang_ext_call(n, pdlang_ext_method_index(n, sel), k, at) ? "ok" : "failed");
        } else if (!strcmp(cmd, "describe")) {
            char *p;
            n = atoi(strtok(0, " \t\n"));
            if (pdlang_ext_describe(n, text, sizeof text) < 0) { printf("d\tnone\n"); continue; }
            for (p = strtok(text, "\n"); p; p = strtok(0, "\n")) print_described(p);
        } else if (!strcmp(cmd, "clocks")) {
            now_ms = atof(strtok(0, " \t\n"));
            pdlang_ext_set_time(now_ms);
            printf("clocks\t%d\n", pdlang_ext_run_clocks(now_ms));
        } else printf("unknown\t%s\n", cmd);
        fflush(stdout);
    }
    return 0;
}
