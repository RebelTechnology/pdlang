/* A synthetic control class that reads two Pd tables only in its `list` method, which names them in its second and
 * third atoms, as Pd's pique does: `<points> <real table> <imaginary table>` sends `list k re im` for each bin k below
 * points / 2 whose power is a local maximum above a tenth of the largest, so its number of messages follows the tables'
 * cells. With SYNPAIR_ONE it sends one list, of the first bin, whatever the cells; with SYNPAIR_HEAP the method also
 * takes and frees a block of its points. */
#include "m_pd.h"
static t_class *synpair_class;
typedef struct _synpair { t_object x_obj; } t_synpair;
static t_float power(t_word *re, t_word *im, int k) { return re[k].w_float * re[k].w_float + im[k].w_float * im[k].w_float; }
static void synpair_list(t_synpair *x, t_symbol *s, int argc, t_atom *argv)
{
    int npts = atom_getfloatarg(0, argc, argv), n, k;
    t_garray *a;
    t_word *re, *im;
    t_float most = 0;
    t_atom at[3];
    (void)s;
    if (!(a = (t_garray *)pd_findbyclass(atom_getsymbolarg(1, argc, argv), garray_class))
        || !garray_getfloatwords(a, &n, &re) || n < npts
        || !(a = (t_garray *)pd_findbyclass(atom_getsymbolarg(2, argc, argv), garray_class))
        || !garray_getfloatwords(a, &n, &im) || n < npts || npts < 4) {
        pd_error(0, "synpair: missing or bad array");
        return;
    }
#ifdef SYNPAIR_HEAP
    freebytes(getbytes(npts * sizeof(t_float)), npts * sizeof(t_float));
#endif
    for (k = 1; k < npts / 2; k++) if (power(re, im, k) > most) most = power(re, im, k);
    for (k = 1; k < npts / 2 - 1; k++) {
#ifndef SYNPAIR_ONE
        if (!(power(re, im, k) > power(re, im, k - 1) && power(re, im, k) >= power(re, im, k + 1)
            && power(re, im, k) > 0.1 * most)) continue;
#endif
        SETFLOAT(at, k);
        SETFLOAT(at + 1, re[k].w_float);
        SETFLOAT(at + 2, im[k].w_float);
        outlet_list(x->x_obj.ob_outlet, &s_list, 3, at);
#ifdef SYNPAIR_ONE
        break;
#endif
    }
}
static void *synpair_new(void)
{
    t_synpair *x = (t_synpair *)pd_new(synpair_class);
    outlet_new(&x->x_obj, &s_list);
    return x;
}
void synpair_setup(void)
{
    synpair_class = class_new(gensym("synpair"), (t_newmethod)synpair_new, 0, sizeof(t_synpair), 0, 0);
    class_addlist(synpair_class, synpair_list);
}
