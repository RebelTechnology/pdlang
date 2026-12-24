/* A synthetic signal external whose first creation atom sets the points of the Pd FFT (the core's fft.c) it runs
 * every time its buffer fills from its input (0: 256; rounded down to a power of two from 128 to 4096), the buffer
 * taken with getbytes; a `size <n>` message sets them at run time as the atom does (with SYNFFT_MSG2 defined, at
 * twice the points the atom would; with SYNFFT_LEAK defined, keeping the old buffer). It outputs the transform's first
 * bin. A test input, not a library class. */
#include "m_pd.h"

static t_class *synfftarg_class;
typedef struct _synfftarg {
    t_object x_obj;
    t_float x_f;
    int x_n;
    int x_fill;
    t_sample *x_buf;
} t_synfftarg;

static int synfftarg_points(t_floatarg f)
{
    int n = 128;
    if (f == 0) return 256;
    while (n < 4096 && 2 * n <= (int)f) n *= 2;
    return n;
}

static t_int *synfftarg_perform(t_int *w)
{
    t_synfftarg *x = (t_synfftarg *)(w[1]);
    t_sample *in = (t_sample *)(w[2]), *out = (t_sample *)(w[3]);
    int i, n = (int)(w[4]);
    for (i = 0; i < n; i++) {
        x->x_buf[x->x_fill] = in[i];
        if (++x->x_fill == x->x_n) {
            mayer_realfft(x->x_n, x->x_buf);
            x->x_fill = 0;
        }
        out[i] = x->x_buf[0];
    }
    return w + 5;
}

static void synfftarg_dsp(t_synfftarg *x, t_signal **sp)
{
    dsp_add(synfftarg_perform, 4, x, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n);
}

static void synfftarg_size(t_synfftarg *x, t_floatarg f)
{
    int n = synfftarg_points(f);
#ifdef SYNFFT_MSG2
    n *= 2;
#endif
#ifndef SYNFFT_LEAK
    freebytes(x->x_buf, x->x_n * sizeof(t_sample));
#endif
    x->x_n = n;
    x->x_buf = (t_sample *)getbytes(n * sizeof(t_sample));
    x->x_fill = 0;
}

static void *synfftarg_new(t_floatarg f)
{
    t_synfftarg *x = (t_synfftarg *)pd_new(synfftarg_class);
    x->x_n = synfftarg_points(f);
    x->x_buf = (t_sample *)getbytes(x->x_n * sizeof(t_sample));
    x->x_fill = 0;
    outlet_new(&x->x_obj, &s_signal);
    return x;
}

static void synfftarg_free(t_synfftarg *x)
{
    freebytes(x->x_buf, x->x_n * sizeof(t_sample));
}

void synfftarg_tilde_setup(void)
{
    synfftarg_class = class_new(gensym("synfftarg~"), (t_newmethod)synfftarg_new, (t_method)synfftarg_free,
                                sizeof(t_synfftarg), 0, A_DEFFLOAT, 0);
    CLASS_MAINSIGNALIN(synfftarg_class, t_synfftarg, x_f);
    class_addmethod(synfftarg_class, (t_method)synfftarg_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(synfftarg_class, (t_method)synfftarg_size, gensym("size"), A_FLOAT, 0);
}
