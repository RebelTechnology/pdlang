/* The `main` of externals/ext_pool_check.sh: the script writes the includes, the `extern` of each lowered class's setup
 * function and the table `cls` (class name, setup) above this text and compiles the result with the externals runtime's own source
 * (externals/extrt/extrt.c is #included, so `S`, the runtime's current state, and `lets` are the runtime's) and the native class objects.
 *
 * It runs every setup in one runtime, creates one instance of each class and runs its `dsp` method, then prints one `m <key> ...`
 * line per figure for the script to read:
 *   m classes <n> <lowered>   m syms <n>   m chars <n>   m methods <n> <class>   m size <bytes> <class>
 *   m sig <n> <class>         m chain <n> <class>        m objsum <bytes>        m heap_peak <bytes>
 *   m csize <class> <bytes>   (one per class: its struct size as the runtime recorded it at class_new)
 *   m noinst <class>          (one per lowered class of which no instance was made) */
int main(void)
{
    int i, n = (int)(sizeof cls / sizeof *cls), maxm = 0, maxmi = 0, maxsig = 0, maxsigi = 0, maxchain = 0, maxchaini = 0;
    int maxsize = 0, maxsizei = 0, k0;
    static t_sample buf[16][64];
    static char made[MAX_CLASSES];
    t_sample *vecs[16];
    for (i = 0; i < 16; i++) vecs[i] = buf[i];
    pdlang_ext_reset(48000, 64, 0);
    for (i = 0; i < n; i++) {
        int before = S.nclasses;
        if (!pdlang_ext_setup(cls[i].setup)) printf("setup of %s abandoned\n", cls[i].name);
        if (S.nclasses == before) printf("setup of %s made no class\n", cls[i].name);
    }
    /* the box classes: a proxy class is a class a setup makes beside its box's, with no constructor (ELSE's `op proxy`) or
     * one that is not patchable (cyclone's `onebang_proxy`, a CLASS_PD class with a constructor of its own) */
    for (i = 0, k0 = 0; i < S.nclasses; i++) k0 += S.classes[i].newm != 0 && S.classes[i].patchable;
    printf("m classes %d %d\n", k0, n);
    for (i = 0; i < S.nclasses; i++) {
        if (S.classes[i].nmeth > maxm) { maxm = S.classes[i].nmeth; maxmi = i; }
        if ((int)S.classes[i].size > maxsize) { maxsize = (int)S.classes[i].size; maxsizei = i; }
        printf("m csize %s %d\n", S.classes[i].name->s_name, (int)S.classes[i].size);
    }
    printf("m methods %d %s\n", maxm, S.classes[maxmi].name->s_name);
    printf("m size %d %s\n", maxsize, S.classes[maxsizei].name->s_name);
    for (i = 0; i < S.nclasses; i++) {
        t_atom a[2];
        int argc, id = -1, nsi = 0, nso = 0, k;
        char ins[300], outs[300];
        for (argc = 0; argc <= 2 && id < 0; argc++) {
            SETFLOAT(&a[0], 1); SETFLOAT(&a[1], 1);
            id = pdlang_ext_new(S.classes[i].name->s_name, argc, a, 0, 0);
        }
        if (id < 0) { printf("no instance of %s\n", S.classes[i].name->s_name); continue; }
        made[i] = 1;
        lets(&S.insts[id], ins, outs);
        for (k = 0; ins[k]; k++) nsi += ins[k] == 's';
        for (k = 0; outs[k]; k++) nso += outs[k] == 's';
        if (nsi + nso > 0) {
            if (!pdlang_ext_dsp(id, vecs, nsi + nso)) printf("dsp of %s refused\n", S.classes[i].name->s_name);
            if (S.insts[id].chain_n > maxchain) { maxchain = S.insts[id].chain_n; maxchaini = i; }
            if (S.insts[id].nsig > maxsig) { maxsig = S.insts[id].nsig; maxsigi = i; }
        }
    }
    /* a lowered class (one of `cls`) no try made an instance of goes unmeasured, which the script fails naming it */
    for (i = 0; i < n; i++) {
        int ci = pdlang_ext_find_class(cls[i].name);
        if (ci < 0 || !made[ci]) printf("m noinst %s\n", cls[i].name);
    }
    printf("m sig %d %s\n", maxsig, S.classes[maxsigi].name->s_name);
    printf("m chain %d %s\n", maxchain, S.classes[maxchaini].name->s_name);
    printf("m objsum %lu\n", (unsigned long)S.obj_top);
    printf("m syms %d\nm chars %d\n", S.nsyms, S.nchars);
    printf("m heap_peak %lu\n", (unsigned long)S.heap_peak_used);
    return 0;
}
