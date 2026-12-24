/* A synthetic control class that reads a Pd table only in a method, which a message names at run time, as Pd's
 * sigmund~'s `list` method does: `read <table>` sends the table's first value. With SYNTAB_CTOR its constructor also
 * looks a table up. */
#include "m_pd.h"
static t_class *syntab_class;
typedef struct _syntab { t_object x_obj; } t_syntab;
static void syntab_read(t_syntab *x, t_symbol *s)
{
    t_garray *a;
    int n;
    t_word *w;
    if ((a = (t_garray *)pd_findbyclass(s, garray_class)) && garray_getfloatwords(a, &n, &w) && n > 0)
        outlet_float(x->x_obj.ob_outlet, w[0].w_float);
}
static void syntab_bang(t_syntab *x) { outlet_float(x->x_obj.ob_outlet, 0); }
static void *syntab_new(void)
{
    t_syntab *x = (t_syntab *)pd_new(syntab_class);
#ifdef SYNTAB_CTOR
    pd_findbyclass(gensym("syntab-default"), garray_class);
#endif
    outlet_new(&x->x_obj, &s_float);
    return x;
}
void syntab_setup(void)
{
    syntab_class = class_new(gensym("syntab"), (t_newmethod)syntab_new, 0, sizeof(t_syntab), 0, 0);
    class_addbang(syntab_class, syntab_bang);
    class_addmethod(syntab_class, (t_method)syntab_read, gensym("read"), A_SYMBOL, 0);
}
