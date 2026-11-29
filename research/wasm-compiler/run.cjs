// Time the wasm-hosted pdlang compiler (build.sh's out/pdlang.{js,wasm}) in Node's V8, as a page would use it:
// the module bytes already in memory (download excluded), the patch and its abstractions written to the
// in-memory file system, `pdlang -c --target=wasm32` run through the exported pdlang_run, the object read back.
//
//   node research/wasm-compiler/run.cjs OUTDIR PATCH.pd [--mode M] [--runs N] [--warmup K] [--obj FILE]
//
// OUTDIR holds pdlang.js and pdlang.wasm. Every `.pd` in PATCH's folder is copied into the module's file
// system beside it (the abstraction search path). Prints one line of key=value timings in milliseconds:
// the standalone WebAssembly.compile of the bytes, the factory's compile + instantiate + runtime start,
// the first (cold) compile, then each timed compile's wall time (after the warm-up runs), their median,
// min and max. --obj writes
// the object of the last run to FILE (for `cmp` with the native compiler's).
'use strict';
const fs = require('fs');
const path = require('path');
const { performance } = require('perf_hooks');

function parseArgs(argv) {
  const a = { mode: 'pdlang', runs: 10, warmup: 2, obj: null, pos: [] };
  for (let i = 0; i < argv.length; i++) {
    const v = argv[i];
    if (v === '--mode') a.mode = argv[++i];
    else if (v === '--runs') a.runs = parseInt(argv[++i], 10);
    else if (v === '--warmup') a.warmup = parseInt(argv[++i], 10);
    else if (v === '--obj') a.obj = argv[++i];
    else a.pos.push(v);
  }
  if (a.pos.length !== 2) {
    console.error('usage: node run.cjs OUTDIR PATCH.pd [--mode M] [--runs N] [--warmup K] [--obj FILE]');
    process.exit(2);
  }
  return a;
}

function median(xs) {
  const s = [...xs].sort((p, q) => p - q);
  const m = s.length >> 1;
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

async function main() {
  const a = parseArgs(process.argv.slice(2));
  const [outdir, patch] = a.pos;
  const bytes = fs.readFileSync(path.join(outdir, 'pdlang.wasm'));
  let t = performance.now();
  await WebAssembly.compile(bytes);
  const wasmCompileMs = performance.now() - t;

  const createPdlang = require(path.resolve(outdir, 'pdlang.js'));
  const out = [];
  t = performance.now();
  const M = await createPdlang({
    wasmBinary: bytes,
    print: (s) => out.push(s),
    printErr: (s) => out.push(s),
  });
  const instantiateMs = performance.now() - t;

  const dir = path.dirname(patch);
  M.FS.mkdir('/work');
  for (const f of fs.readdirSync(dir)) {
    if (f.endsWith('.pd')) M.FS.writeFile('/work/' + f, fs.readFileSync(path.join(dir, f)));
  }
  const args = ['pdlang', '-c', '--target=wasm32', '-fcompat=' + a.mode, '/work/' + path.basename(patch), '-o', '/work/out.o'];
  // argv for the exported pdlang_run (pdlang-wasm.patch, src/main.rs), built once in the module's heap.
  const argv = M._malloc(4 * args.length);
  args.forEach((s, i) => M.setValue(argv + 4 * i, M.stringToNewUTF8(s), 'i32'));
  const times = [];
  let rc = 0;
  let firstMs = 0;
  for (let i = 0; i < a.warmup + a.runs; i++) {
    out.length = 0;
    t = performance.now();
    rc = M._pdlang_run(args.length, argv);
    const ms = performance.now() - t;
    if (rc !== 0) {
      console.error(`run ${i}: exit ${rc}\n${out.join('\n')}`);
      process.exit(1);
    }
    if (i === 0) firstMs = ms;
    if (i >= a.warmup) times.push(ms);
  }
  if (a.obj) fs.writeFileSync(a.obj, M.FS.readFile('/work/out.o'));
  const f = (x) => x.toFixed(1);
  console.log(
    `patch=${patch} mode=${a.mode} wasm_compile_ms=${f(wasmCompileMs)} instantiate_ms=${f(instantiateMs)} ` +
      `first_compile_ms=${f(firstMs)} ` +
      `runs=${times.length} warmup=${a.warmup} median_ms=${f(median(times))} min_ms=${f(Math.min(...times))} ` +
      `max_ms=${f(Math.max(...times))} obj_bytes=${M.FS.stat('/work/out.o').size} all_ms=${times.map(f).join(',')}`
  );
}

main().catch((e) => {
  console.error(e);
  process.exit(1);
});
