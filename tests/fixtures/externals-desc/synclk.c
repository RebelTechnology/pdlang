/* A synthetic signal class that sends its lists from a clock, as Pd's fiddle~ does: its perform routine sets the clock
 * every fourth block, and the clock's function sends a list of NLIST atoms (default 2) out of its list outlet. With
 * SYNCLK_VARY the lists alternate between NLIST and NLIST + 1 atoms. */
#include "m_pd.h"
#ifndef NLIST
#define NLIST 2
#endif
static t_class *synclk_class;
typedef struct _synclk { t_object x_obj; t_float x_f; t_clock *x_clock; t_outlet *x_out; int x_blocks, x_sent; } t_synclk;
static void synclk_tick(t_synclk *x)
{
    t_atom at[NLIST + 1];
    int i, n = NLIST;
#ifdef SYNCLK_VARY
    if (x->x_sent & 1) n++;
#endif
    for (i = 0; i < n; i++) SETFLOAT(&at[i], i + x->x_blocks);
    x->x_sent++;
    outlet_list(x->x_out, 0, n, at);
}
static t_int *synclk_perform(t_int *w)
{
    t_synclk *x = (t_synclk *)w[1];
    if (++x->x_blocks % 4 == 0) clock_delay(x->x_clock, 0);
    return w + 2;
}
static void synclk_dsp(t_synclk *x, t_signal **sp)
{
    (void)sp;
    dsp_add(synclk_perform, 1, x);
}
static void synclk_free(t_synclk *x) { clock_free(x->x_clock); }
static void *synclk_new(void)
{
    t_synclk *x = (t_synclk *)pd_new(synclk_class);
    x->x_f = 0;
    x->x_blocks = x->x_sent = 0;
    x->x_out = outlet_new(&x->x_obj, &s_list);
    x->x_clock = clock_new(x, (t_method)synclk_tick);
    return x;
}
void synclk_tilde_setup(void)
{
    synclk_class = class_new(gensym("synclk~"), (t_newmethod)synclk_new, (t_method)synclk_free, sizeof(t_synclk), 0, 0);
    CLASS_MAINSIGNALIN(synclk_class, t_synclk, x_f);
    class_addmethod(synclk_class, (t_method)synclk_dsp, gensym("dsp"), A_CANT, 0);
}
