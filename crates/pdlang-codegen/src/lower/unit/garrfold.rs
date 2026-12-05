//! The garray methods a load-time message runs on an `#X array` that [`super::loadfix`] folds into the table's size and
//! points, in libpd / pdlang mode: `resize`, `sinesum`, `cosinesum` and `normalize`, as Pd 0.56-5 computes them
//! (`src/g_array.c` at f009fd8d: `garray_resize_long` :1327, `garray_dofo` :955, `garray_sinesum` :988,
//! `garray_cosinesum` :1012, `garray_normalize` :1036).
//!
//! The libpd library is built with `-ffast-math`, and its `garray_dofo` is not the source's sum (measured from
//! `objdump -dr` of `g_array.o` in the image's `/opt/libpd/lib/libpd.a`): for point `i` it takes `x = i * phaseincr`
//! (`phaseincr = 2 pi / N`) and partial `j`'s argument as `(j + 1) * x` (sine) or `j * x` (cosine), drops the `0 +` of
//! the DC term (the first partial's term is the sum's start; the cosine's is the partial itself, `cos 0` being 1), and
//! with five or more partials sums partials 1 to 4k in two lanes, four partials a step (lane `l` adds `t(j + l) +
//! t(j + 2 + l)`; with an odd number of steps the first step's pair is the lanes' start, else `0 +` it), then adds
//! `lane1 + lane0` to the first term and the last `(partials - 1) mod 4` terms one by one. That vector path calls
//! libmvec's `_ZGVbN2v_sin` / `_ZGVbN2v_cos`, which this module computes with the scalar `sin` / `cos` (the glibc of
//! the build): a point there can differ from Pd's by a double's last bits, which the stored float almost never shows.
//! Four or fewer partials take glibc's scalar `sin` / `cos` in Pd as here, so those points are Pd's bits.

use pdlang_control::control::{MAtom, MAX_TABLE_LEN};

/// Pd's `atom_getfloat` of a binbuf atom: the decimal read as a double (`strtod`), then stored as a t_float.
pub(super) fn atom_f32(text: &str) -> Option<f32> {
    let v: f64 = text.parse().ok()?;
    let f = v as f32;
    f.is_finite().then_some(f)
}

/// The text of one `#A` value: the f32's exact decimal (its f64 value), so the table's parse gives the same float.
pub(super) fn point_text(v: f32) -> String {
    format!("{}", v as f64)
}

/// Run garray message `m` (its selector, then float atoms) on the table's points `pts`, as Pd does. `None`, with
/// `pts` unchanged, for what is not folded: another selector, a symbol atom, an atom count the method does not take
/// (`sinesum` / `cosinesum` with fewer than two atoms Pd refuses with an error post; `normalize` takes at most one), a
/// `sinesum` / `cosinesum` size that is no power of two other than 0 (Pd posts "rounding to N points"), or a size past
/// [`MAX_TABLE_LEN`].
pub(super) fn apply(pts: &mut Vec<f32>, m: &[MAtom]) -> Option<()> {
    let (MAtom::Sym(head), rest) = m.split_first()? else {
        return None;
    };
    let fs: Vec<f32> = rest
        .iter()
        .map(|a| match a {
            MAtom::F(x) if x.is_finite() => Some(*x),
            _ => None,
        })
        .collect::<Option<_>>()?;
    match (head.as_str(), fs.as_slice()) {
        ("resize", [n]) => {
            // `garray_doresize`: the float to a long (truncated), at least 1; the first points kept, new ones zero.
            let n = (*n as i64).max(1);
            if n as u64 > MAX_TABLE_LEN {
                return None;
            }
            pts.resize(n as usize, 0.0);
        }
        ("sinesum", [n, partials @ ..]) if !partials.is_empty() => *pts = dofo(*n, partials, true)?,
        ("cosinesum", [n, partials @ ..]) if !partials.is_empty() => {
            *pts = dofo(*n, partials, false)?
        }
        ("normalize", []) => normalize(pts, 0.0),
        ("normalize", [f]) => normalize(pts, *f),
        _ => return None,
    }
    Some(())
}

/// The points `garray_dofo` leaves (the module text's order): `N` (a float, truncated; 0 is 4096) must be a power of
/// two, and the table becomes `N + 3` points, each the sum of the partials over the whole table.
pub(super) fn dofo(n: f32, partials: &[f32], sine: bool) -> Option<Vec<f32>> {
    let n = match n as i64 {
        0 => 4096,
        k => k,
    };
    if n <= 0 || n > i64::from(i32::MAX) || !(n as u64).is_power_of_two() {
        return None;
    }
    let len = n + 3;
    if len as u64 > MAX_TABLE_LEN {
        return None;
    }
    let phaseincr = std::f64::consts::TAU / n as f64;
    let terms = partials.len();
    let steps = (terms - 1) / 4;
    let mut out = Vec::with_capacity(len as usize);
    for i in 0..len {
        let x = i as f64 * phaseincr;
        let t = |j: usize| {
            let v = f64::from(partials[j]);
            if sine {
                v * ((j as f64 + 1.0) * x).sin()
            } else {
                v * (j as f64 * x).cos()
            }
        };
        let mut sum = if sine { t(0) } else { f64::from(partials[0]) };
        let mut next = 1;
        if terms >= 5 {
            let pair = |j: usize| [t(j) + t(j + 2), t(j + 1) + t(j + 3)];
            let mut lanes = [0.0f64; 2];
            for s in 0..steps {
                let v = pair(1 + 4 * s);
                if s == 0 && steps % 2 == 1 {
                    lanes = v;
                } else {
                    lanes = [lanes[0] + v[0], lanes[1] + v[1]];
                }
            }
            sum += lanes[1] + lanes[0];
            next = 1 + 4 * steps;
        }
        for j in next..terms {
            sum += t(j);
        }
        out.push(sum as f32);
    }
    Some(out)
}

/// `garray_normalize`: a factor of 0 or less is 1; every point times `f / max |point|` (in double, stored as a float)
/// when that maximum is above 0, else the points stay.
pub(super) fn normalize(pts: &mut [f32], f: f32) {
    let f = if f <= 0.0 { 1.0 } else { f };
    let maxv = pts.iter().fold(0.0f64, |m, v| m.max(f64::from(*v).abs()));
    if maxv > 0.0 {
        let r = f64::from(f) / maxv;
        for v in pts.iter_mut() {
            *v = (f64::from(*v) * r) as f32;
        }
    }
}
