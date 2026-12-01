//! libpd / pdlang mode: the creation arguments of an `array` or `text` box that Pd's constructor never reads.
//!
//! Each constructor reads its flags, its name and a fixed number of fields, then posts `warning: <class> ignoring
//! extra argument: ...` for whatever is left and builds the box without it: `array_define_new` (src/x_array.c 154),
//! `array_size_new` (407; it names itself `array setline`), `array_rangeop_new` for `array sum` / `get` / `set` /
//! `quantile` / `random` / `max` / `min` (542); `text_define_new` (src/x_text.c 294), `text_get_new` (804),
//! `text_set_new` (901), `text_insert_new` (1013), `text_delete_new` (1068), `text_size_new` (1120),
//! `text_tolist_new` (1174), `text_fromlist_new` (1205), `text_sequence_new` (1563), at f009fd8d. `text search` reads
//! every word as a key and has no such post.
//!
//! [`extra_words`] finds where those words start. A box whose words Pd reads hold something it posts about (an
//! unknown flag, a field that is not a number), or that pdlang refuses for another reason, is left as it is: its
//! refusal stays the one [`pd_array_args`] / [`text_box`] gives.

use super::{Arg, Node};
use crate::control::prims::{is_pd_array_box, pd_array_args};
use crate::control::symvals::text::{is_pd_text_box, text_box};

/// How many leading arguments of `text_client_argparse` read: `-s STRUCT FIELD` (three symbols), else one name.
fn text_client(a: &[Arg]) -> usize {
    match a.first() {
        Some(Arg::Sym(s)) if s == "-s" => {
            if matches!((a.get(1), a.get(2)), (Some(Arg::Sym(_)), Some(Arg::Sym(_)))) {
                3
            } else {
                0
            }
        }
        Some(Arg::Sym(_)) => 1,
        _ => 0,
    }
}

/// The leading flags of a constructor's `while (argc && argv->a_type == A_SYMBOL && *s_name == '-')` loop: how many
/// arguments they take, each flag's own count given by `width(flag, arguments left from it)`.
fn flags(a: &[Arg], width: impl Fn(&str, &[Arg]) -> usize) -> usize {
    let mut i = 0;
    while let Some(Arg::Sym(s)) = a.get(i) {
        if !s.starts_with('-') {
            break;
        }
        i += width(s, &a[i..]);
    }
    i
}

fn is_num(a: Option<&Arg>) -> bool {
    matches!(a, Some(Arg::Num(_)))
}

fn is_sym(a: Option<&Arg>) -> bool {
    matches!(a, Some(Arg::Sym(_)))
}

/// The number of arguments after the subcommand that Pd's `array` constructor reads, or `None` for a subcommand it
/// does not know.
fn array_read(sub: Option<&str>, a: &[Arg]) -> Option<usize> {
    let mut i;
    match sub {
        None | Some("d" | "define") => {
            i = flags(a, |f, rest| match f {
                "-yrange" | "-pix" if is_num(rest.get(1)) && is_num(rest.get(2)) => 3,
                _ => 1,
            });
            if is_sym(a.get(i)) {
                i += 1;
            }
            if is_num(a.get(i)) {
                i += 1;
            }
        }
        Some(s) => {
            let size = s == "size";
            if !size
                && !matches!(
                    s,
                    "sum" | "get" | "set" | "quantile" | "random" | "max" | "min"
                )
            {
                return None;
            }
            // `-s STRUCT FIELD` (and, past `array size`, `-f TEMPLATE FIELD`); any other flag is one word.
            i = flags(a, |f, rest| match f {
                "-s" | "-f"
                    if (!size || f == "-s") && is_sym(rest.get(1)) && is_sym(rest.get(2)) =>
                {
                    3
                }
                _ => 1,
            });
            if is_sym(a.get(i)) {
                i += 1;
            }
            if !size {
                for _ in 0..2 {
                    if is_num(a.get(i)) {
                        i += 1;
                    }
                }
            }
        }
    }
    Some(i)
}

/// The number of arguments after the subcommand that Pd's `text` constructor reads, or `None` for `text search`
/// (it reads every word) and a subcommand Pd does not know.
fn text_read(sub: Option<&str>, a: &[Arg]) -> Option<usize> {
    Some(match sub {
        None | Some("d" | "define") => {
            let i = flags(a, |_, _| 1);
            i + usize::from(is_sym(a.get(i)))
        }
        // The line / field numbers: Pd reads that many atoms whatever they are (a symbol is its other post, which
        // `text_box` refuses).
        Some("get" | "set" | "insert") => {
            let c = text_client(a);
            let k = if sub == Some("insert") { 1 } else { 2 };
            c + (a.len() - c).min(k)
        }
        Some("delete" | "size" | "tolist" | "fromlist") => text_client(a),
        Some("sequence") => {
            let c = text_client(a);
            c + flags(&a[c..], |f, rest| match f {
                "-w" if rest.len() >= 2 => 2,
                "-t" if rest.len() >= 3 => 3,
                _ => 1,
            })
        }
        _ => return None,
    })
}

/// For an `array` or `text` box with arguments its Pd constructor never reads: the index of the first of them and
/// the class and subcommand as Pd names it (`array define`, `text get`). `None` when
/// every argument is read, the box is of another class, or the box without those arguments is still one pdlang
/// refuses (its refusal then stays as it is).
pub(super) fn extra_words(n: &Node) -> Option<(usize, String)> {
    let array = is_pd_array_box(n);
    if !array && !is_pd_text_box(n) {
        return None;
    }
    let (sub, skip) = match n.args.first() {
        Some(Arg::Sym(s)) => (Some(s.as_str()), 1),
        _ => (None, 0),
    };
    let rest = &n.args[skip..];
    let read = if array {
        array_read(sub, rest)?
    } else {
        text_read(sub, rest)?
    };
    if read >= rest.len() {
        return None;
    }
    let keep = skip + read;
    let mut t = n.clone();
    t.args.truncate(keep);
    let builds = if array {
        pd_array_args(&t).is_ok()
    } else {
        text_box(&t).is_ok()
    };
    if !builds {
        return None;
    }
    let sub = match sub {
        Some("d") | None => "define",
        Some(s) => s,
    };
    Some((keep, format!("{} {}", n.name, sub)))
}

/// One argument as Pd posts it (`postatom`: a float `%g`, here its `f32` value).
pub(super) fn word(a: &Arg) -> String {
    match a {
        Arg::Num(v) => format!("{}", *v as f32),
        Arg::Sym(s) => s.clone(),
    }
}
