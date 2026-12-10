/* extrt_group.c: rewrite the externals runtime's bitcode as the driver would before linking it into a patch's module,
 * through LLVM's C API (the calls inkwell wraps: LLVMSetSection, LLVMGetOrInsertComdat, LLVMSetComdat).
 *
 *   extrt_group IN.bc OUT.bc [--sections] [--comdat NAME | --comdat-each PREFIX]
 *
 * --sections     each defined function goes in a section of its own, `.text.<name>`, and each defined named global in
 *                `.rodata.<name>`, `.bss.<name>` or `.data.<name>` (constant, zero-initialised, other): what clang's
 *                -ffunction-sections -fdata-sections give, but as attributes of the module, because a TargetMachine
 *                made through the C API has no function-sections option. Private globals (string literals) keep
 *                the code generator's mergeable sections. ELF only: a wasm object has a section per function anyway.
 * --comdat NAME  every definition (functions and globals, private ones too) goes in the one COMDAT group NAME.
 * --comdat-each PREFIX
 *                every definition goes in a group of its own, `PREFIX.<name>` (a private global: `PREFIX.<name>`
 *                of its own name too).
 *
 * Prints one line: the counts of functions and globals rewritten. Exit 0, 1 on a read, verify or write error, 2 on
 * a usage error. */
#include <llvm-c/Analysis.h>
#include <llvm-c/BitReader.h>
#include <llvm-c/BitWriter.h>
#include <llvm-c/Comdat.h>
#include <llvm-c/Core.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void usage(void)
{
    fprintf(stderr, "usage: extrt_group IN.bc OUT.bc [--sections] [--comdat NAME | --comdat-each PREFIX]\n");
    exit(2);
}

/* "<a><b>" in a static buffer */
static const char *cat(const char *a, const char *b)
{
    static char buf[4096];
    snprintf(buf, sizeof buf, "%s%s", a, b);
    return buf;
}

static void group(LLVMModuleRef m, LLVMValueRef v, const char *one, const char *each)
{
    char name[4096];
    size_t len;
    const char *n = LLVMGetValueName2(v, &len);
    if (one) {
        LLVMSetComdat(v, LLVMGetOrInsertComdat(m, one));
    } else if (each) {
        snprintf(name, sizeof name, "%s.%.*s", each, (int)len, n);
        LLVMSetComdat(v, LLVMGetOrInsertComdat(m, name));
    }
}

int main(int argc, char **argv)
{
    const char *in, *out, *one = NULL, *each = NULL;
    int sections = 0, i;
    if (argc < 3) usage();
    in = argv[1];
    out = argv[2];
    for (i = 3; i < argc; i++) {
        if (!strcmp(argv[i], "--sections")) sections = 1;
        else if (!strcmp(argv[i], "--comdat") && i + 1 < argc) one = argv[++i];
        else if (!strcmp(argv[i], "--comdat-each") && i + 1 < argc) each = argv[++i];
        else usage();
    }
    if (one && each) usage();

    LLVMContextRef ctx = LLVMContextCreate();
    LLVMMemoryBufferRef buf;
    char *err = NULL;
    if (LLVMCreateMemoryBufferWithContentsOfFile(in, &buf, &err)) {
        fprintf(stderr, "extrt_group: %s: %s\n", in, err);
        return 1;
    }
    LLVMModuleRef m;
    if (LLVMParseBitcodeInContext2(ctx, buf, &m)) {
        fprintf(stderr, "extrt_group: %s: not bitcode\n", in);
        return 1;
    }

    long nf = 0, ng = 0;
    for (LLVMValueRef f = LLVMGetFirstFunction(m); f; f = LLVMGetNextFunction(f)) {
        if (LLVMIsDeclaration(f)) continue;
        size_t len;
        const char *n = LLVMGetValueName2(f, &len);
        if (sections) LLVMSetSection(f, cat(".text.", n));
        group(m, f, one, each);
        nf++;
    }
    for (LLVMValueRef g = LLVMGetFirstGlobal(m); g; g = LLVMGetNextGlobal(g)) {
        if (LLVMIsDeclaration(g)) continue;
        size_t len;
        const char *n = LLVMGetValueName2(g, &len);
        LLVMLinkage l = LLVMGetLinkage(g);
        if (sections && l != LLVMPrivateLinkage && !LLVMGetSection(g)) {
            LLVMValueRef init = LLVMGetInitializer(g);
            const char *pre = LLVMIsGlobalConstant(g) ? ".rodata." : (init && LLVMIsNull(init)) ? ".bss." : ".data.";
            LLVMSetSection(g, cat(pre, n));
        }
        group(m, g, one, each);
        ng++;
    }

    if (LLVMVerifyModule(m, LLVMPrintMessageAction, &err)) {
        fprintf(stderr, "extrt_group: %s: the rewritten module does not verify\n", in);
        return 1;
    }
    if (LLVMWriteBitcodeToFile(m, out)) {
        fprintf(stderr, "extrt_group: %s: cannot write\n", out);
        return 1;
    }
    printf("extrt_group: %s: %ld functions, %ld globals%s%s%s\n", out, nf, ng, sections ? ", a section each" : "",
           one ? ", group " : each ? ", a group each, " : "", one ? one : each ? each : "");
    return 0;
}
