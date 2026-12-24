/* A synthetic control class with a second box name for its constructor, as Pd's fiddle~ has `fiddle`: its setup adds
 * the creator `synal.b` with the class's creation types. With SYNAL_OTHER the creator takes two floats, not the class's
 * one. */
#include "m_pd.h"
static t_class *synal_class;
typedef struct _synal { t_object x_obj; t_float x_v; } t_synal;
static void synal_bang(t_synal *x) { outlet_float(x->x_obj.ob_outlet, x->x_v); }
static void *synal_new(t_floatarg f)
{
    t_synal *x = (t_synal *)pd_new(synal_class);
    x->x_v = f;
    outlet_new(&x->x_obj, &s_float);
    return x;
}
void synal_setup(void)
{
    synal_class = class_new(gensym("synal"), (t_newmethod)synal_new, 0, sizeof(t_synal), 0, A_DEFFLOAT, 0);
    class_addbang(synal_class, synal_bang);
#ifdef SYNAL_OTHER
    class_addcreator((t_newmethod)synal_new, gensym("synal.b"), A_DEFFLOAT, A_DEFFLOAT, 0);
#else
    class_addcreator((t_newmethod)synal_new, gensym("synal.b"), A_DEFFLOAT, 0);
#endif
}
