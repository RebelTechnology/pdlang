/* A synthetic external whose outlet count is its first creation argument: the descriptor generator fits
 * `outlets = arg0 + 0` to it. A test input, not a library class. */
#include "m_pd.h"

static t_class *synvar_class;
typedef struct _synvar { t_object x_obj; } t_synvar;

static void *synvar_new(t_floatarg f)
{
    t_synvar *x = (t_synvar *)pd_new(synvar_class);
    int i, n = (int)f;
    for (i = 0; i < n; i++) outlet_new(&x->x_obj, &s_float);
    return x;
}
static void synvar_bang(t_synvar *x) { outlet_float(x->x_obj.ob_outlet, 1); }

void synvar_setup(void)
{
    synvar_class = class_new(gensym("synvar"), (t_newmethod)synvar_new, 0, sizeof(t_synvar), 0, A_DEFFLOAT, 0);
    class_addbang(synvar_class, synvar_bang);
}
