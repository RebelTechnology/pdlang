/* A synthetic external whose outlet count is the square of its creation argument: no linear form fits it, so the
 * descriptor holds the measured table. A test input, not a library class. */
#include "m_pd.h"

static t_class *synsq_class;
typedef struct _synsq { t_object x_obj; } t_synsq;

static void *synsq_new(t_floatarg f)
{
    t_synsq *x = (t_synsq *)pd_new(synsq_class);
    int i, n = (int)f;
    for (i = 0; i < n * n; i++) outlet_new(&x->x_obj, &s_float);
    return x;
}

void synsq_setup(void)
{
    synsq_class = class_new(gensym("synsq"), (t_newmethod)synsq_new, 0, sizeof(t_synsq), 0, A_DEFFLOAT, 0);
}
