/* A synthetic control class whose setup posts a version line, as Pd's fiddle~ does: its `size` method resizes a buffer,
 * which a manifest's `msgheap` line measures; that measurement refuses a run with a post, and the setup's is not one of
 * the class's (libpd's start-up print hook drops it). */
#include "m_pd.h"
#include <stdlib.h>
static t_class *synsp_class;
typedef struct _synsp { t_object x_obj; float *x_buf; int x_n; } t_synsp;
static void synsp_size(t_synsp *x, t_floatarg f)
{
    int n = f < 1 ? 1 : (int)f;
    float *p = (float *)realloc(x->x_buf, sizeof(float) * n);
    if (p) { x->x_buf = p; x->x_n = n; }
}
static void synsp_bang(t_synsp *x) { outlet_float(x->x_obj.ob_outlet, x->x_n); }
static void synsp_free(t_synsp *x) { free(x->x_buf); }
static void *synsp_new(void)
{
    t_synsp *x = (t_synsp *)pd_new(synsp_class);
    x->x_buf = 0;
    x->x_n = 0;
    outlet_new(&x->x_obj, &s_float);
    return x;
}
void synsp_setup(void)
{
    synsp_class = class_new(gensym("synsp"), (t_newmethod)synsp_new, (t_method)synsp_free, sizeof(t_synsp), 0, 0);
    class_addbang(synsp_class, synsp_bang);
    class_addmethod(synsp_class, (t_method)synsp_size, gensym("size"), A_FLOAT, 0);
    post("synsp version 1.0");
}
