/* A synthetic signal external that runs Pd's real FFT (the core's fft.c) of 256 points every block, filled from its
 * input, and outputs the transform's first bin; a `size <n>` message sets the transform's points at run time, up to
 * 16384. A test input, not a library class. */
#include "m_pd.h"

#define SYNFFT_MAX 16384

static t_class *synfft_class;
typedef struct _synfft {
    t_object x_obj;
    t_float x_f;
    int x_n;
    int x_fill;
    t_sample x_buf[SYNFFT_MAX];
} t_synfft;

static t_int *synfft_perform(t_int *w)
{
    t_synfft *x = (t_synfft *)(w[1]);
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

static void synfft_dsp(t_synfft *x, t_signal **sp)
{
    dsp_add(synfft_perform, 4, x, sp[0]->s_vec, sp[1]->s_vec, (t_int)sp[0]->s_n);
}

static void synfft_size(t_synfft *x, t_floatarg f)
{
    int n = 64;
    while (n < SYNFFT_MAX && n < (int)f) n *= 2;
    x->x_n = n;
    x->x_fill = 0;
}

static void *synfft_new(void)
{
    t_synfft *x = (t_synfft *)pd_new(synfft_class);
    x->x_n = 256;
    x->x_fill = 0;
    outlet_new(&x->x_obj, &s_signal);
    return x;
}

void synfft_tilde_setup(void)
{
    synfft_class = class_new(gensym("synfft~"), (t_newmethod)synfft_new, 0, sizeof(t_synfft), 0, 0);
    CLASS_MAINSIGNALIN(synfft_class, t_synfft, x_f);
    class_addmethod(synfft_class, (t_method)synfft_dsp, gensym("dsp"), A_CANT, 0);
    class_addmethod(synfft_class, (t_method)synfft_size, gensym("size"), A_FLOAT, 0);
}
