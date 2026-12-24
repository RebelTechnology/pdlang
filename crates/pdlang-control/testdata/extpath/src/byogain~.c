/* SPDX-License-Identifier: GPL-3.0-or-later */
/* byogain~: a signal times a gain, the class the descriptor path (--ext-path) is tested with. pdlang builds in no
 * descriptor for it and libpd does not carry it, so its suite rows load crates/pdlang-control/testdata/extpath/descriptors/byogain~.desc
 * and link this file into both pdlang's build and the libpd oracle.
 *
 *   [byogain~ <gain>]  one signal inlet (a float there is its constant signal), one signal outlet: in * gain
 *   gain <f>           a method: sets the gain (the creation argument's, 1 when none)
 */

#include "m_pd.h"

static t_class *byogain_class;

typedef struct _byogain
{
    t_object x_obj;
    t_float x_f;
    t_float x_gain;
} t_byogain;

static t_int *byogain_perform(t_int *w)
{
    t_byogain *x = (t_byogain *)(w[1]);
    t_sample *in = (t_sample *)(w[2]);
    t_sample *out = (t_sample *)(w[3]);
    int n = (int)(w[4]);
    t_sample g = x->x_gain;
    while (n--)
        *out++ = *in++ * g;
    return (w + 5);
}

static void byogain_dsp(t_byogain *x, t_signal **sp)
{
    dsp_add(byogain_perform, 4, x, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n);
}

static void byogain_gain(t_byogain *x, t_floatarg g)
{
    x->x_gain = g;
}

static void *byogain_new(t_symbol *s, int argc, t_atom *argv)
{
    t_byogain *x = (t_byogain *)pd_new(byogain_class);
    (void)s;
    x->x_f = 0;
    x->x_gain = argc > 0 ? atom_getfloatarg(0, argc, argv) : 1;
    outlet_new(&x->x_obj, &s_signal);
    return (x);
}

void byogain_tilde_setup(void)
{
    byogain_class = class_new(gensym("byogain~"), (t_newmethod)byogain_new, 0, sizeof(t_byogain), 0, A_GIMME, 0);
    class_addmethod(byogain_class, (t_method)byogain_dsp, gensym("dsp"), A_CANT, 0);
    CLASS_MAINSIGNALIN(byogain_class, t_byogain, x_f);
    class_addmethod(byogain_class, (t_method)byogain_gain, gensym("gain"), A_FLOAT, 0);
}
