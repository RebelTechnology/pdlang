//! Cycle 91 (w1-cycbit, B78 BF-7 / BF-24 / BF-25): the four cyclone bitwise objects `bitand~` `bitor~` `bitxor~` `bitnot~`.
//! Their libs/cyclone abstraction reads no creation argument (a `$n`-free body: a creation argument of any kind is
//! unused), and an inlet with no signal connection (never connected, or fed only by a message, which is dropped) reads
//! hvcc's ZERO buffer: `x OP 0`, `0 OP y`, `0 OP 0`, `~0 = -1`. Quotes
//! `35ea9b65:harness/evidence/cycbit-cycle91/hvcc_quotes91.txt` BT01-BT23; probes batch 19 `crates/pdlang-codegen/testdata/forms-probes/probes/f88_b[aoxn]*` (the ones
//! named below; the batch's others are the compliance suite's `tests/patches/hvfsig/hvfsig-f88_b*.pd`) and own `crates/pdlang-codegen/testdata/cycbit-cycle91/probes/f91_cb*`; every expected signal below was also measured on hvcc native and
//! emcc (`own/hvcc_check.txt`, `forms/hvcc_check.txt`).

use super::*;

/// A probe by its path relative to the repository root, or by an absolute path (the crate's own `testdata/`).
fn load(rel: &str) -> Patch {
    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let path = root.join(rel).to_string_lossy().into_owned();
    let text = std::fs::read_to_string(&path).expect("probe");
    pdlang_front::pdtree::load_patch_file(&path, &text).expect("loads")
}

/// `pdlang_render` of `blocks` blocks of `bs` samples (block-major `[bs L][bs R]`), JIT-executed, split to (L, R).
fn render(p: &Patch, bs: usize, blocks: usize) -> (Vec<f32>, Vec<f32>) {
    use inkwell::targets::{InitializationConfig, Target};
    use inkwell::OptimizationLevel;
    let ctx = Context::create();
    let m = build_module_from_graph(&ctx, "m", p).unwrap_or_else(|e| panic!("lowers: {}", e));
    m.verify().expect("verifies");
    Target::initialize_native(&InitializationConfig::default()).expect("native target");
    let ee = m
        .create_jit_execution_engine(OptimizationLevel::None)
        .expect("jit engine");
    type RenderFn = unsafe extern "C" fn(*mut f32, f64, i32, i32);
    let f = unsafe { ee.get_function::<RenderFn>("pdlang_render") }.expect("pdlang_render");
    let mut out = vec![f32::NAN; 2 * bs * blocks];
    unsafe { f.call(out.as_mut_ptr(), 48000.0, bs as i32, blocks as i32) };
    let (mut l, mut r) = (Vec::new(), Vec::new());
    for b in 0..blocks {
        l.extend_from_slice(&out[2 * b * bs..2 * b * bs + bs]);
        r.extend_from_slice(&out[2 * b * bs + bs..2 * b * bs + 2 * bs]);
    }
    (l, r)
}

fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

const BS: usize = 480;
const BLOCKS: usize = 12;

/// `(float) (int) x`: C's truncation toward zero (the probes' operands are in the int range).
fn trunc(x: f32) -> f32 {
    (x as i32) as f32
}

/// The left channel as `f(right)` for every sample (the right channel is the probe's tap of the operand).
fn left_is(rel: &str, f: impl Fn(f32) -> f32) {
    let (l, r) = render(&load(rel), BS, BLOCKS);
    assert!(
        r.iter().any(|v| *v != 0.0),
        "{}: the tap is not silent",
        rel
    );
    for (i, (a, b)) in l.iter().zip(&r).enumerate() {
        assert_eq!(a.to_bits(), f(*b).to_bits(), "{}: sample {}", rel, i);
    }
}

/// The left channel is the constant `v` in every sample.
fn left_const(rel: &str, v: f32) {
    let (l, _) = render(&load(rel), BS, BLOCKS);
    assert!(
        l.iter().all(|x| x.to_bits() == v.to_bits()),
        "{}: not the constant {}",
        rel,
        v
    );
}

/// BF-7 (BT04-BT09): a creation argument of any kind is unused: the batch-19 forms with an argument render bit for bit
/// as the same patch with the argument removed (ba03 ba30 bo03 bo30 bx03 bx30 with a signal in both inlets, ba04 bo04
/// bx04 with the right inlet unconnected, bn17 `bitnot~ 3`).
#[test]
fn creation_args_are_unused() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba04.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba30.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo04.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo30.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx04.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx30.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn17.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb01.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb02.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb04.pd"
        ),
    ] {
        let with = load(rel);
        let mut without = with.clone();
        let mut n_args = 0;
        for n in without.nodes.iter_mut() {
            if n.name.contains("bit") {
                n_args += n.args.len();
                n.args.clear();
            }
        }
        assert!(n_args > 0, "{}: the probe has an argument", rel);
        let (a, ar) = render(&with, BS, BLOCKS);
        let (b, br) = render(&without, BS, BLOCKS);
        assert_eq!(bits(&a), bits(&b), "{}", rel);
        assert_eq!(bits(&ar), bits(&br), "{}", rel);
    }
    // the values themselves (not only "same as without"): ba03 is x & 255, bo03 x | 1023-ish, bx03 x ^ 1023-ish, bn17 ~x
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba03.pd"
        ),
        |x| ((x as i32) & 255) as f32,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn17.pd"
        ),
        |x| (!(x as i32)) as f32,
    );
}

/// BF-25 (BT13-BT16): an inlet with NO connection reads ZERO. Right inlet unconnected: `x & 0` is +0 (ba05), `x | 0` and
/// `x ^ 0` are `(float) (int) x` (bo05 bx05). Left inlet unconnected: `0 & y` is +0 (ba06), `0 | y` and `0 ^ y` are
/// `(float) (int) y` (bo06 bx06).
#[test]
fn unconnected_inlet_reads_zero() {
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba05.pd"
        ),
        0.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba06.pd"
        ),
        0.0,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo05.pd"
        ),
        trunc,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx05.pd"
        ),
        trunc,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo06.pd"
        ),
        trunc,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx06.pd"
        ),
        trunc,
    );
    // bitnot~ with nothing connected: (float) ~0 = -1 in every sample (bn13 bn14, own cb09 inside a [pd sub])
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn13.pd"
        ),
        -1.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn14.pd"
        ),
        -1.0,
    );
}

/// BF-24 (BT11 BT17): a message into an inlet goes nowhere, so a control-only inlet reads ZERO as well (ba07 bo07 bx07
/// the right inlet, ba08 bo08 bx08 the left one: `0 OP 255`).
#[test]
fn control_only_inlet_reads_zero() {
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba07.pd"
        ),
        0.0,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo07.pd"
        ),
        trunc,
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx07.pd"
        ),
        trunc,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba08.pd"
        ),
        0.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bo08.pd"
        ),
        255.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bx08.pd"
        ),
        255.0,
    );
    // own: `bitand~ 3` with a message-only right inlet (cb15), `bitor~ 3` with a message-only left one (cb16)
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb15.pd"
        ),
        0.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb16.pd"
        ),
        255.0,
    );
}

/// BT13: the pruning recurses into a nested graph. A `[pd sub]` whose inlet~ has nothing connected outside feeds ZERO to
/// the abstraction inside (cb08 `bitor~` right inlet, cb09 `bitnot~`); a control `[inlet]` of the sub into a bitwise
/// inlet is dropped (cb10).
#[test]
fn unconnected_inlet_in_a_sub_patch_reads_zero() {
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb08.pd"
        ),
        trunc,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb09.pd"
        ),
        -1.0,
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb10.pd"
        ),
        0.0,
    );
}

/// A bitwise output with an unconnected inlet feeds other objects like any signal (cb06 `bitor~ -> lessthan~ 0`, cb07
/// `greaterthan~ 0 -> bitxor~ 4` with the left inlet unconnected, cb12 `bitnot~ -> bitand~` with nothing connected
/// into the `bitnot~`: -1 & 255).
#[test]
fn zero_inlet_outputs_feed_other_objects() {
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb06.pd"
        ),
        |x| {
            if trunc(x) < 0.0 {
                1.0
            } else {
                0.0
            }
        },
    );
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb07.pd"
        ),
        |x| {
            if x > 0.0 {
                1.0
            } else {
                0.0
            }
        },
    );
    left_const(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb12.pd"
        ),
        255.0,
    );
}

/// The two zero inlets of two different instances are independent values (cb11: `bitor~` + `bitxor~`, both with the
/// right inlet unconnected, summed: 2 * (float) (int) x).
#[test]
fn two_instances_with_zero_inlets_sum() {
    left_is(
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/cycbit-cycle91/probes/f91_cb11.pd"
        ),
        |x| trunc(x) + trunc(x),
    );
}

/// Refusals that remain TRUE: a bitwise object still needs its OWN signal wiring to exist; the removed texts ("has
/// creation args ... pdlang does not model", "no connection into node N inlet M") no longer come from these four.
#[test]
fn old_refusals_are_gone() {
    for rel in [
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba03.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_ba05.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn13.pd"
        ),
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/testdata/forms-probes/probes/f88_bn17.pd"
        ),
    ] {
        let ctx = Context::create();
        let r = build_module_from_graph(&ctx, "m", &load(rel));
        assert!(r.is_ok(), "{}: {:?}", rel, r.err());
    }
}
