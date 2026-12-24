//! The class table of the C externals pdlang knows (docs/DESIGN-externals.md sections 1.4 and 2.3): the built-in
//! descriptors (`externals/descriptors/<class>.desc` of Pd's `extra/` classes), embedded, parsed and validated once,
//! the descriptors loaded from `--ext-path` (section 2.10), and what the compiler asks of
//! them without running any C: the let shapes, the object size, the heap-size rule over the creation arguments, the
//! scalar each signal inlet starts with (`inlet_scalars`), the most messages a call of each method sends (`sends`), the
//! shapes Pd makes multichannel (`multiout`), the creation values that keep the lets the descriptor holds (`letvalues`),
//! the lets at the other values (`letshapes`), what a list of any length sends (`listsends`), the atoms a constant name may take (`symatoms`), the heap each growing message method takes (`msgheap`) and the check of the creation arguments against the types
//! `class_new` listed.
//!
//! A descriptor is one `key value` pair per line (the writer is `tests/tools/ext_descgen.py`), in a format named by its
//! optional `format` line (1 when absent, [`FORMAT_MAX`] the newest read). The parser refuses, with a text naming the
//! class and the key, a descriptor that a later stage could not trust: a format newer than this compiler reads (before
//! any other key is looked at), a missing, repeated or unknown key, a key of a later format than the descriptor
//! declares, a malformed value, a `pd` line other than the externals runtime this compiler was written against, an external that
//! allocates in its `perform` routine, and a variadic let shape other than the measured `table` (one row of lets per
//! probed argument vector, [`ExtClass::check_shape`]).
//!
//! The classes are consulted in `libpd` / `pdlang` mode only; `hvcc` mode never sees them.

use crate::pdparse::Arg;
use pdlang_front::diag;
use pdlang_front::diag::{Code, Diag};
use pdlang_front::ids::InletIdx;
use pdlang_front::ids::NodeId;
use pdlang_front::ids::OutletIdx;
use std::sync::OnceLock;

#[cfg(test)]
#[path = "ext_lb_fixture.rs"]
pub(super) mod ext_lb_fixture;
#[cfg(test)]
#[path = "ext_letshapes_tests.rs"]
mod ext_letshapes_tests;
#[cfg(test)]
#[path = "ext_listsends_tests.rs"]
mod ext_listsends_tests;
#[cfg(test)]
#[path = "ext_tests.rs"]
mod ext_tests;

/// The built-in descriptors, in class-name order: the classes of Pd's own `extra/` directory. Every other class,
/// cyclone's among them, lowers only from a descriptor loaded with `--ext-path` ([`ExtClass::load_ext_path`]).
const DESCRIPTORS: [&str; 8] = [
    include_str!("../../../../externals/descriptors/bob~.desc"),
    include_str!("../../../../externals/descriptors/bonk~.desc"),
    include_str!("../../../../externals/descriptors/choice.desc"),
    include_str!("../../../../externals/descriptors/fiddle~.desc"),
    include_str!("../../../../externals/descriptors/loop~.desc"),
    include_str!("../../../../externals/descriptors/lrshift~.desc"),
    include_str!("../../../../externals/descriptors/pique.desc"),
    include_str!("../../../../externals/descriptors/sigmund~.desc"),
];

/// The keys of a descriptor, in the order the writer emits them. `inlet_scalars`, `proxy_inlets`, `sends`, `multiout`,
/// `letvalues`, `msgheap`, `flags` and `heap_args` are the optional keys: the writer emits `inlet_scalars` only for a class whose
/// constructor gave a signal inlet a value, `proxy_inlets` only for a class with an inlet that forwards every message to a
/// proxy object, `sends` (the most messages each method sends from each outlet) only for a class with no signal let,
/// `close_sends` (what the `loadbang` method sends when Pd calls it with `LB_CLOSE`: [`ExtClass::close_sends`]) only for
/// a class whose close-time call sends, and `multiout` (the shapes Pd makes multichannel: [`MultiOut`]), `letvalues` (the creation values that give the class the
/// lets of its `inlets` / `outlets` lines: [`LetValues`]), `letshapes` (the lets and what goes with them at the other
/// values of a one-entry `letvalues` line: [`LetShape`]), `listsends` (what a float or a list of any length sends:
/// [`ListRule`]), `symatoms` (the atoms of a method's message a constant name may take: [`ExtClass::symatoms`]),
/// `outshapes` (each outlet's messages by selector and atoms: [`ExtClass::outshapes`]), `echoparts` (the outlets that
/// send parts of the message a call got: [`ExtClass::echoparts`]), `stored` (the outlets that send a message an earlier
/// call kept: [`ExtClass::stored`]), `msgheap` (the heap each growing message method takes:
/// [`MsgHeap`]) and `flags` (what a creation flag does to the heap or the lets: [`CtorFlag`]) only for a class its
/// library's manifest asks it to probe for them, `heap_args` (the heap a sizing creation atom takes: [`ArgHeap`])
/// only for a class whose manifest vectors measure such an atom, and `heap_sr` (how the constructor's heap grows with
/// the sample rate: [`ExtClass::heap_sr`]) only for a class whose heap with no creation atom grows with it, and `tables`
/// (the Pd tables its creation atoms name: [`ExtClass::tables`]) only for a class its library's manifest names so, and
/// `leaks` (the creation flags and methods that turn on a heap leak: [`Leak`]) only for a class its library's manifest
/// gives a `leak` line, and `needs` (what the class reads and only other classes make: [`Needs`]) only for a class its
/// library's manifest gives a `needs` line.
/// `format` (the descriptor format, [`FORMAT_MAX`]) is optional too: the writer emits it only for a descriptor that uses
/// a key of a format above 1.
///
/// Each key is paired with the descriptor format that introduced it: a descriptor that uses a key must declare that
/// format or a later one, so a reader that knows the format knows every key it may hold.
const KEYS: [(&str, u32); 40] = [
    ("format", 1),
    ("class", 1),
    ("setup", 1),
    ("library", 1),
    ("pd", 1),
    ("creation", 1),
    ("inlets", 1),
    ("outlets", 1),
    ("methods", 1),
    ("size", 1),
    ("heap_ctor", 1),
    ("heap_msg", 1),
    ("clocks", 1),
    ("alloc_in_perform", 1),
    ("emits_from_perform", 1),
    ("variadic", 1),
    ("inlet_scalars", 1),
    ("proxy_inlets", 1),
    ("sends", 1),
    ("close_sends", 6),
    ("multiout", 1),
    ("letvalues", 1),
    ("letshapes", 12),
    ("listsends", 13),
    ("symatoms", 15),
    ("outshapes", 16),
    ("echoparts", 19),
    ("stored", 20),
    ("msgheap", 1),
    ("flags", 2),
    ("heap_args", 3),
    ("heap_sr", 4),
    ("tables", 5),
    ("leaks", 7),
    ("needs", 8),
    ("heap_pow2", 9),
    ("aliases", 10),
    ("fft_points", 10),
    ("words", 10),
    ("heap_shape", 11),
];

/// The newest descriptor format this compiler reads; it reads every format from 1 to this one. A descriptor with no
/// `format` line is format 1. The format moves when a key is added whose meaning an older reader would miss, and is
/// apart from the `pd` line ([`PD_LINE`]), which names the runtime the measurements were made with. Format 2 added
/// `flags`: a reader of format 1 would build a flag's instance with too small a heap; format 3 `heap_args`, for the
/// same reason over a sizing creation atom; format 4 `heap_sr`, for the same reason above 48 kHz; format 5 `tables`: a
/// reader of format 4 would make the instance with no table to read; format 6 `close_sends`: a reader of format 5 would
/// build such a box inside a sub-patch with no call where Pd's sends; format 7 `leaks`: a reader of format 6 would build
/// a box whose fixed heap a leaking call runs out of, the dropped call leaving the instance inert; format 8 `needs`: a
/// reader of format 7 would build a box that reads a table no class of the patch makes; format 9 `heap_pow2` and the
/// `flags` line's `hangs` entry: a reader of format 8 would build the box with the bare box's heap or one whose
/// constructor never returns; format 10 `tables method <selector>`, `aliases`, `fft_points` and a `flags` entry's
/// `ilog2` rule: a reader of format 9 would build a box that reads a table named at run time, one with no FFT tables,
/// or one whose heap its flag's rule under-counts; format 11 `heap_shape`: a reader of format 10 would build a box of
/// another creation shape than the default with the default shape's heap; format 12 `letshapes`: a reader of format 11
/// would miss the lets a box has at a value of one of its rows; format 13 `listsends`: a reader of format 12 would
/// miss what a list of two or more floats sends from a class that sends the list it got; format 14 a `tables method
/// <selector>` line's `atoms` (the message's atoms that name its tables): a reader of format 13 would refuse the line;
/// format 15 `symatoms`: a reader of format 14 would refuse a constant name the descriptor admits; format 16
/// `outshapes`: a reader of format 15 would refuse a connection from an outlet whose messages the line gives; format
/// 17 an `outshapes` selector class, `(s)` or `(n)` ([`OutSel`]): a reader of format 16 would take it for a literal
/// selector, which no message matches; format 18 a `symatoms` entry `<slot>=*`: a reader of format 17 would refuse
/// it as malformed; format 19 `echoparts`: a reader of format 18 would drop the messages of an outlet that sends a
/// call's names on; format 20 `stored`: a reader of format 19 would drop the messages of an outlet that sends one an
/// earlier call kept; format 21 an `echoparts` line with `*` or `whole`: a reader of format 20 would refuse either as
/// malformed, and a `stored bang` line: a reader of format 20 would refuse it so too; format 22 a `symatoms` entry of
/// the `list` or `anything` slot beside a `listsends` rule that names the atoms it sends ([`ListKind::names_atoms`]): a
/// reader of format 21 would build such a call's arms for floats and drop each message with a name; format 23 an
/// `echoparts` line beside a `listsends` entry of the `list` method: a reader of format 22 would refuse a list with
/// a name the `symatoms` line admits, and send a one-atom list on as the atom; format 24 a `variadic table` row with
/// parts after its lets or a `*` atom ([`ShapeRow`]): a reader of format 23 would read a part's words as lets, and `*` as
/// a symbol.
const FORMAT_MAX: u32 = 24;
/// The format of a `variadic table` row with parts after its lets (`heap <bytes>` first) or a `*` atom.
const TABLE_LETS_FORMAT: u32 = 24;
/// The format of an `echoparts` line beside a `listsends` entry of the `list` method.
const ECHOPARTS_LIST_FORMAT: u32 = 23;
/// The format of a `symatoms` entry whose names a `listsends` rule places ([`ExtClass::list_sends`]).
const SYMATOMS_DEALT_FORMAT: u32 = 22;
/// The format of a `stored bang` line.
const STORED_BANG_FORMAT: u32 = 21;
/// The format of an `echoparts` line with `*` or `whole`.
const ECHOPARTS_WHOLE_FORMAT: u32 = 21;
/// The format of an `outshapes` shape whose selector is `(s)` or `(n)`.
const OUTSHAPES_SEL_FORMAT: u32 = 17;
/// The format of a `symatoms` entry `<slot>=*` (every atom of the slot's messages).
const SYMATOMS_ALL_FORMAT: u32 = 18;
/// The atoms a `symatoms` entry `<slot>=*` admits a name at: every atom one call carries (`ext_q`'s
/// `EXT_CALL_MAX_FLOATS`, the runtime's call buffer).
pub(crate) const SYMATOMS_ALL_ATOMS: usize = 256;

/// The selectors `class_addbang` .. `class_addanything` file in a fixed slot of the runtime's class, in its method-index
/// order.
const SLOTS: [&str; 5] = ["bang", "float", "symbol", "list", "anything"];

/// The only `pd` line the runtime accepts: the Pd release and commit the runtime's `m_pd.h` is, and the version of the
/// runtime's introspection the descriptor was measured with (`-DEXTRT_DESCRIBE`, `tests/tools/ext_descgen.py`). It is not
/// the entry-point ABI a compiled patch links against (`EXTRT_ABI`, `externals/extrt/extrt.c`), which moves with the
/// calls `pdlang_init` makes while the measurements stay valid.
const PD_LINE: &str = "0.56-5 f009fd8d extrt 1";

/// An argument type `class_new` was given for the constructor (`src/m_class.c`, `pd_typedmess`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreationType {
    /// `A_FLOAT`: a float, required.
    Float,
    /// `A_DEFFLOAT`: a float, 0 when absent.
    DefFloat,
    /// `A_SYMBOL`: a symbol, required.
    Symbol,
    /// `A_DEFSYM`: a symbol, the empty symbol when absent.
    DefSym,
    /// `A_GIMME`: the whole argument list, any atoms, none required. It is the only type a constructor with it lists.
    Gimme,
}

impl CreationType {
    fn parse(tok: &str) -> Option<CreationType> {
        match tok {
            "A_FLOAT" => Some(CreationType::Float),
            "A_DEFFLOAT" => Some(CreationType::DefFloat),
            "A_SYMBOL" => Some(CreationType::Symbol),
            "A_DEFSYM" => Some(CreationType::DefSym),
            "A_GIMME" => Some(CreationType::Gimme),
            _ => None,
        }
    }

    /// The `class_new` spelling.
    pub fn name(self) -> &'static str {
        match self {
            CreationType::Float => "A_FLOAT",
            CreationType::DefFloat => "A_DEFFLOAT",
            CreationType::Symbol => "A_SYMBOL",
            CreationType::DefSym => "A_DEFSYM",
            CreationType::Gimme => "A_GIMME",
        }
    }

    fn is_float(self) -> bool {
        matches!(self, CreationType::Float | CreationType::DefFloat)
    }

    fn is_required(self) -> bool {
        matches!(self, CreationType::Float | CreationType::Symbol)
    }
}

/// One inlet or outlet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Let {
    /// `s`: a signal let.
    Signal,
    /// A control let. An inlet token `c` is `Control(None)` (the class's own methods answer, or for a proxy inlet the
    /// proxy class's: [`ExtClass::proxy`]) and `c:<selector>` is
    /// `Control(Some(selector))` (the let forwards that message: `peakamp~`'s `ft1`); an outlet token is always
    /// `c:<type>`: the type symbol the constructor gave `outlet_new` (`c:float`), except for a `list` outlet, whose
    /// token carries the number of atoms of every list it sends (`c:list2`: [`Let::list_len`]), and an untyped outlet
    /// that sends one atom for a float or a bang (`c:list1`).
    Control(Option<String>),
}

/// The most atoms one message out of an outlet carries to the queue: the runtime's outlet hook buffer
/// (`PDLANG_EXT_OUTLET_MAX` in externals/extrt/extrt.c, which a unit test keeps equal) clips a longer one, so a `list<N>`
/// outlet type of more is refused.
pub(crate) const LIST_OUTLET_MAX: usize = 64;

/// The length `N` of an outlet type `list<N>` (1 to [`LIST_OUTLET_MAX`], plain decimal). A one-atom list reaches a
/// float method as a float (`pd_defaultlist`), so `list1` is what an outlet sends that a float or a bang in answers with
/// one atom (`scale`'s untyped outlet, which sends as many atoms as the list it got).
fn list_length(sel: &str) -> Option<usize> {
    let digits = sel.strip_prefix("list")?;
    let n = digits.parse::<usize>().ok()?;
    (digits == n.to_string() && (1..=LIST_OUTLET_MAX).contains(&n)).then_some(n)
}

impl Let {
    /// The number of floats of the list a `c:list<N>` outlet sends, `None` for any other let.
    pub fn list_len(&self) -> Option<usize> {
        match self {
            Let::Control(Some(sel)) => list_length(sel),
            _ => None,
        }
    }
}

/// The heap a class allocates in its constructor and `dsp` method, as a function of the creation arguments.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeRule {
    /// `const N`.
    Const(i64),
    /// `arg<i> * c` and `arg<i> * c + d`: creation argument `i` times `mul`, plus `add`.
    Affine { arg: usize, mul: i64, add: i64 },
    /// `count * c` and `count * c + d`: the number of creation atoms times `mul`, plus `add` (a class that copies its
    /// arguments, `initmess`).
    Count { mul: i64, add: i64 },
}

/// The largest heap a rule may give: the runtime counts bytes in a 32-bit word.
const MAX_HEAP: f64 = u32::MAX as f64;

impl SizeRule {
    fn parse(v: &str) -> Result<SizeRule, Diag> {
        let t: Vec<&str> = v.split_whitespace().collect();
        let int = |s: &str| {
            s.parse::<i64>()
                .map_err(|_| format!("`{}` is not an integer", s))
        };
        match t.as_slice() {
            ["const", n] => Ok(SizeRule::Const(int(n)?)),
            ["count", "*", c] | ["count", "*", c, "+", _] => Ok(SizeRule::Count {
                mul: int(c)?,
                add: if t.len() == 5 { int(t[4])? } else { 0 },
            }),
            [a, "*", c] | [a, "*", c, "+", _] if a.starts_with("arg") => {
                let arg = a[3..]
                    .parse::<usize>()
                    .map_err(|_| format!("`{}` is not an argument reference `arg<i>`", a))?;
                let add = if t.len() == 5 { int(t[4])? } else { 0 };
                Ok(SizeRule::Affine {
                    arg,
                    mul: int(c)?,
                    add,
                })
            }
            _ => Err(diag!(
                "`{}` is not a size rule (`const N`, `arg<i> * c`, `arg<i> * c + d`, `count * c` or `count * c + d`)",
                v
            )),
        }
    }

    /// The size in bytes for these creation atoms. An affine rule needs its argument: it is refused when it is
    /// missing, a symbol, negative, or when the result is negative or does not fit 32 bits.
    pub fn eval(&self, args: &[Arg]) -> Result<u32, Diag> {
        let v = match *self {
            SizeRule::Const(n) => n as f64,
            SizeRule::Count { mul, add } => args.len() as f64 * mul as f64 + add as f64,
            SizeRule::Affine { arg, mul, add } => {
                let a = match args.get(arg) {
                    None => return Err(diag!("creation argument {} is missing", arg)),
                    Some(Arg::Sym(s)) => {
                        return Err(diag!(
                            "creation argument {} (`{}`) is a symbol, not a number",
                            arg,
                            s
                        ))
                    }
                    Some(Arg::Num(n)) => *n,
                };
                if !a.is_finite() {
                    return Err(diag!("creation argument {} ({}) is not finite", arg, a)
                        .code(Code::BadArgument));
                }
                if a < 0.0 {
                    return Err(diag!("creation argument {} ({}) is negative", arg, a));
                }
                a.floor() * mul as f64 + add as f64
            }
        };
        if !(0.0..=MAX_HEAP).contains(&v) {
            return Err(diag!("the size {} is outside 0..={}", v, u32::MAX));
        }
        Ok(v as u32)
    }
}

/// How the heap a message method takes adds up over its calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsgHeapKind {
    /// `peak`: the method resizes what it holds, so a second call takes no more than the first; the rule is the
    /// instance's whole heap after one call (its constructor's blocks included), and a box needs its largest message's.
    Peak,
    /// `each`: every call takes more and keeps it (a block never freed); the rule is what one call adds.
    Each,
}

/// One entry of the `msgheap` line: the heap a message method takes, as a function of the message's atoms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MsgHeap {
    /// The method's selector, one of the class's methods.
    pub selector: String,
    /// The size rule over the message: `arg<i>` is its float atom `i`, `count` the number of its atoms.
    pub rule: SizeRule,
    pub kind: MsgHeapKind,
    /// `sr`: the rule was measured at [`MsgHeap::SR`] and its argument is a duration whose sample count grows with the
    /// sample rate (`allpass.rev~`'s `size <ms>`), so a rate `R` evaluates it at `ceil(ceil(a) * R / MsgHeap::SR)` for
    /// the argument `a` (docs/DESIGN-externals.md 2.3: an upper bound, exact at whole milliseconds at 48 and 96 kHz).
    pub per_sample_rate: bool,
}

impl MsgHeap {
    /// The sample rate the `msgheap` rules are measured at (`tests/tools/ext_descgen.py`), the one an `sr` entry scales
    /// from.
    pub const SR: u32 = 48000;

    /// The bytes the rule gives for a message of the float atoms `atoms` at the sample rate `max_sr`: each atom rounded
    /// up to an integer before it is read, an `sr` rule's argument then scaled to `max_sr`
    /// ([`MsgHeap::per_sample_rate`]). `Ok(None)` when the rule reads an atom the message lacks, or one that is negative
    /// or not finite: the classes clamp such a size up to their least, which their constructor's heap holds. An error
    /// when the result does not fit 32 bits.
    pub fn eval(&self, atoms: &[f32], max_sr: u32) -> Result<Option<u64>, String> {
        let v = match self.rule {
            SizeRule::Const(n) => n as f64,
            SizeRule::Count { mul, add } => atoms.len() as f64 * mul as f64 + add as f64,
            SizeRule::Affine { arg, mul, add } => {
                let Some(&a) = atoms.get(arg) else {
                    return Ok(None);
                };
                if !a.is_finite() || a < 0.0 {
                    return Ok(None);
                }
                let mut a = f64::from(a).ceil();
                if self.per_sample_rate {
                    a = (a * f64::from(max_sr) / f64::from(Self::SR)).ceil();
                }
                a * mul as f64 + add as f64
            }
        };
        if v < 0.0 {
            return Ok(None);
        }
        if v > MAX_HEAP {
            return Err(format!("the size {} is outside 0..={}", v, u32::MAX));
        }
        Ok(Some(v as u64))
    }
}

/// What one creation flag does, an entry of the `flags` line (docs/DESIGN-externals.md 2.3): the generator made the
/// instance with the creation atoms `<flag> <v>` alone at the manifest's values `v`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlagRule {
    /// `heap <rule> [sr]`: the flag's float sizes the heap. The rule is the instance's whole heap after its constructor
    /// and `dsp` with the flag's float as `arg0`, evaluated as a `msgheap` rule is ([`MsgHeap::eval`]; `sr`: the float
    /// is a duration).
    Heap {
        rule: SizeRule,
        per_sample_rate: bool,
    },
    /// `refused`: with the flag the instance has other lets, or an outlet sends other messages, than the descriptor's
    /// lines hold (`rand.f -n 3` sends lists of three floats from its float outlet).
    Refused,
    /// `hangs` (format 9): with the flag the constructor never returns (ELSE's `fdn.rev~` reads `-exp` without moving
    /// past it), so the box is refused wherever the flag stands.
    Hangs,
    /// `heap arg0 * a + ilog2 * e [+ d] within LO HI` (format 10): the heap over the flag's float `x` (rounded up to an
    /// integer `n`) is `a n + e floor(log2 n) + d` (`sigmund~ -npts`: a buffer of `n` points beside a few entries per
    /// octave of `n`), measured at powers of two from `LO` to `HI` and checked as a bound between them; a box with the
    /// flag's float outside them is refused by name.
    HeapLog2 {
        mul: i64,
        log2_mul: i64,
        add: i64,
        within: (u32, u32),
    },
}

impl FlagRule {
    /// Does the entry size the heap (`heap`, with either rule)?
    fn sizes_heap(&self) -> bool {
        matches!(self, FlagRule::Heap { .. } | FlagRule::HeapLog2 { .. })
    }
}

/// The bytes of a `heap ... ilog2 ...` flag entry ([`FlagRule::HeapLog2`]) at the float `x`: an error when `x` is
/// outside the entry's `within` range or the result passes 32 bits.
fn heap_log2_bytes(
    mul: i64,
    log2_mul: i64,
    add: i64,
    within: (u32, u32),
    x: f64,
) -> Result<u64, String> {
    if !(f64::from(within.0)..=f64::from(within.1)).contains(&x) {
        return Err(format!(
            "{} is outside {}..={}, the values its rule was measured between",
            x, within.0, within.1
        ));
    }
    let n = x.ceil();
    let v = mul as f64 * n + log2_mul as f64 * n.log2().floor() + add as f64;
    if !(0.0..=MAX_HEAP).contains(&v) {
        return Err(format!("the size {} is outside 0..={}", v, u32::MAX));
    }
    Ok(v as u64)
}

/// One entry of the `leaks` line, `<trigger> <call>` (docs/DESIGN-externals.md 2.3): the generator measured that once the
/// trigger is on, each call of the method `call` keeps a heap block the class never frees (ELSE's `envgen~` with a
/// sustain point copies its release segments to a fresh block on each attack), so no fixed heap serves the instance:
/// a box that turns it on is refused ([`ExtClass::leak_flag_refusal`], [`ExtClass::leak_msg_refusal`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leak {
    /// A creation flag (`-suspoint`), on when a float other than 0 follows it in the creation atoms; or the selector of
    /// a method (`suspoint`), on when any message calls it.
    pub trigger: String,
    /// The selector of the method the generator measured leaking (`attack`); the class may run the same code from
    /// another method or its perform routine.
    pub call: String,
}

impl Leak {
    /// Is the trigger a creation flag (a word `-<word>`), not a method?
    pub fn is_flag(&self) -> bool {
        is_flag_word(&self.trigger)
    }
}

/// Is `s` a creation flag as the generator writes one (`tests/tools/ext_descgen.py` `is_flag`): `-` then a character that is
/// not a digit, `.` or `-`?
fn is_flag_word(s: &str) -> bool {
    let mut c = s.chars();
    c.next() == Some('-')
        && c.next()
            .is_some_and(|k| !k.is_ascii_digit() && k != '.' && k != '-' && !k.is_whitespace())
}

/// The end of the text of a box that turns on a `leaks` trigger ([`ExtClass::leak_flag_refusal`],
/// [`ExtClass::leak_msg_refusal`]), and their `id`: why the box is not built.
pub(crate) const LEAK_REFUSAL: &str =
    "a block the C external never frees (its descriptor's `leaks` line), which the \
     instance's fixed heap runs out of, so it is not lowered in libpd / pdlang mode";

/// One entry of the `flags` line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CtorFlag {
    /// The flag as a patch writes it, `-size`.
    pub flag: String,
    pub rule: FlagRule,
}

/// A `pair` entry of the `flags` line, `<a> <b> pair A B C D`: the instance's heap with the creation atoms
/// `<a> x <b> y` alone is `A x y + B x + C y + D` bytes, fitted over the grid of the two flags' manifest values
/// (`rand.hist -size 1000 -eq 1`: the `-eq` table holds `eq` entries per element).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagPair {
    pub flags: [String; 2],
    pub coef: [i64; 4],
}

impl FlagPair {
    /// The bytes for the floats `x` (after the first flag) and `y`, each rounded up to an integer and a negative one
    /// read as 0. An error when the result is negative or passes 32 bits.
    fn eval(&self, x: f64, y: f64) -> Result<u64, String> {
        let (x, y) = (x.max(0.0).ceil(), y.max(0.0).ceil());
        let [a, b, c, d] = self.coef.map(|k| k as f64);
        let v = a * x * y + b * x + c * y + d;
        if !(0.0..=MAX_HEAP).contains(&v) {
            return Err(format!("the size {} is outside 0..={}", v, u32::MAX));
        }
        Ok(v as u64)
    }
}

/// One entry of the `heap_args` line, `arg<i> [upto V] heap <rule> [sr]` (docs/DESIGN-externals.md 2.3): the
/// generator made the instance with creation vectors whose float atom `i` sizes the heap, and the rule is the
/// instance's whole heap after its constructor and `dsp` over that atom, evaluated as a `msgheap` rule is
/// ([`MsgHeap::eval`]; `sr`: the atom is a duration). A box reads it at the largest float atom from position `i` on,
/// so a flag before the atom or a later float the class takes as the size (`mov.avg~ 10 5000`) is covered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArgHeap {
    /// The creation atom the rule reads, `arg<i>`.
    pub arg: usize,
    /// `upto V`: the largest value the generator measured where one rule over the atom does not hold past it (a
    /// size the C caps or that grows other than linearly); a box with a larger atom is refused by name.
    pub upto: Option<u32>,
    /// `const N`, or a rule of `arg<i>` with a slope of 0 or more.
    pub rule: SizeRule,
    pub per_sample_rate: bool,
}

/// One term of the `heap_pow2` line ([`HeapPow2`]): what the float after a creation flag adds to the heap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagTerm {
    /// The flag as a patch writes it, `-size`.
    pub flag: String,
    /// `pow2`: the term is `mul * 2^n`; `line`: `mul * n`.
    pub pow2: bool,
    pub mul: i64,
    /// `n` when the atoms hold no such flag (the constructor's own value).
    pub default: i64,
    /// The bounds the constructor clips `n` to after it read the atoms (`clip lo hi`, or `min lo` with no upper one).
    pub lo: i64,
    pub hi: Option<i64>,
}

/// The `heap_pow2` line, `<term> ; ... ; const K ; upto U` (docs/DESIGN-externals.md 2.3): the heap of a constructor
/// that sizes a buffer of a power of two of one flag's float beside blocks of another flag's (ELSE's `fdn.rev~ -size n
/// -max m`, `2^n` floats and five blocks of `m`) is the sum of its terms ([`FlagTerm`]) and `K`, each term over the
/// float after its flag truncated to an integer as the constructor reads it (a flag given twice at its larger float),
/// its default when the flag is absent, clipped to its bounds. The heap of a box of the class is this sum alone:
/// `heap_ctor` holds the bare box's, and a box past `U`, the most heap the externals runtime measured the line in,
/// is refused by name ([`HeapPow2::eval`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeapPow2 {
    pub terms: Vec<FlagTerm>,
    pub add: i64,
    pub upto: u64,
}

/// The largest exponent of a `pow2` term: `mul * 2^hi` stays exact in an `f64` and the sum is compared with `upto`.
const POW2_HI_MAX: i64 = 62;

impl HeapPow2 {
    /// The bytes the line gives for the creation atoms `args` of a box of `cls` (an `f64` sum compared before any cast).
    /// An error naming the box: a flag of a term with no float after it (the constructor fails there), a float that is
    /// not finite, or a sum past `upto` (code `class-not-lowered`).
    fn eval(&self, cls: &ExtClass, args: &[Arg]) -> Result<u64, Diag> {
        let mut sum = self.add as f64;
        for t in &self.terms {
            let mut largest: Option<f64> = None;
            for (i, _) in args
                .iter()
                .enumerate()
                .filter(|(_, a)| matches!(a, Arg::Sym(s) if *s == t.flag))
            {
                let Some(Arg::Num(v)) = args.get(i + 1) else {
                    return Err(diag!(
                        "`{}` has the flag `{}` with no float after it at creation argument {}: the constructor of `{}` \
                         reads `{} <float>` only (its descriptor's `heap_pow2` line), so it is not lowered in libpd / \
                         pdlang mode",
                        cls.call(args),
                        t.flag,
                        i,
                        cls.name,
                        t.flag
                    )
                    .code(Code::BadArgument));
                };
                if !v.is_finite() {
                    return Err(diag!(
                        "`{}`: the float after the flag `{}` at creation argument {} is not finite",
                        cls.call(args),
                        t.flag,
                        i
                    )
                    .code(Code::BadArgument));
                }
                largest = Some(largest.map_or(*v, |l| l.max(*v)));
            }
            let mut n = largest
                .map_or(t.default as f64, f64::trunc)
                .max(t.lo as f64);
            if let Some(hi) = t.hi {
                n = n.min(hi as f64);
            }
            sum += t.mul as f64 * if t.pow2 { 2f64.powi(n as i32) } else { n };
        }
        if !(0.0..=self.upto as f64).contains(&sum) {
            return Err(diag!(
                "`{}`: its descriptor's `heap_pow2` line gives {} bytes of heap, past the {} the externals runtime \
                 measured the line in, so it is not lowered in libpd / pdlang mode",
                cls.call(args),
                sum,
                self.upto
            )
            .code(Code::ClassNotLowered));
        }
        Ok(sum as u64)
    }
}

/// Parse the `heap_pow2` value ([`HeapPow2`]): entries joined by ` ; `, each `<flag> pow2|line <c> default <d> clip
/// <lo> <hi>` or `<flag> line <c> default <d> min <lo>`, then `const K` and `upto U`, in that order. `c`, `lo` and
/// `U` are not negative, `lo <= d` and `d <= hi`, a `pow2` term has its `hi`, at most [`POW2_HI_MAX`], and each flag
/// is listed once.
fn parse_heap_pow2(v: &str) -> Result<HeapPow2, Diag> {
    let entries: Vec<&str> = v.split(';').map(str::trim).collect();
    let n = entries.len();
    if n < 3 {
        return Err(diag!(
            "`{}`: want `<term> ; ... ; const K ; upto U`, at least one term",
            v
        ));
    }
    let int = |entry: &str, s: &str| {
        s.parse::<i64>()
            .map_err(|_| diag!("`{}`: `{}` is not an integer", entry, s))
    };
    let add = match entries[n - 2].split_whitespace().collect::<Vec<_>>()[..] {
        ["const", k] => int(entries[n - 2], k)?,
        _ => return Err(diag!("`{}`: want `const K` before `upto`", entries[n - 2])),
    };
    let upto = match entries[n - 1].split_whitespace().collect::<Vec<_>>()[..] {
        ["upto", u] => u.parse::<u64>().map_err(|_| {
            diag!(
                "`{}`: `{}` is not a non-negative integer",
                entries[n - 1],
                u
            )
        })?,
        _ => return Err(diag!("`{}`: want `upto U` last", entries[n - 1])),
    };
    let mut terms: Vec<FlagTerm> = Vec::new();
    for entry in &entries[..n - 2] {
        let t: Vec<&str> = entry.split_whitespace().collect();
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `<flag> pow2|line <c> default <d> clip <lo> <hi>` or `<flag> line <c> \
                 default <d> min <lo>`)",
                entry
            )
        };
        let (flag, kind, mul, default, lo, hi) = match t[..] {
            [f, k, c, "default", d, "clip", lo, hi] => (f, k, c, d, lo, Some(hi)),
            [f, k, c, "default", d, "min", lo] => (f, k, c, d, lo, None),
            _ => return Err(malformed()),
        };
        let flag = unescape_selector(flag)?;
        if !is_flag_word(&flag) {
            return Err(diag!("`{}`: `{}` is not a flag `-<word>`", entry, flag));
        }
        if terms.iter().any(|x| x.flag == flag) {
            return Err(diag!("flag `{}` is listed twice", flag));
        }
        let pow2 = match kind {
            "pow2" => true,
            "line" => false,
            _ => return Err(malformed()),
        };
        let (mul, default, lo) = (int(entry, mul)?, int(entry, default)?, int(entry, lo)?);
        let hi = hi.map(|h| int(entry, h)).transpose()?;
        if mul < 0 || lo < 0 || default < lo || hi.is_some_and(|h| default > h) {
            return Err(diag!(
                "`{}`: the factor and the lower bound are not negative, and the default lies within the bounds",
                entry
            ));
        }
        if pow2 && !hi.is_some_and(|h| h <= POW2_HI_MAX) {
            return Err(diag!(
                "`{}`: a `pow2` term clips its exponent to at most {}",
                entry,
                POW2_HI_MAX
            ));
        }
        terms.push(FlagTerm {
            flag,
            pow2,
            mul,
            default,
            lo,
            hi,
        });
    }
    Ok(HeapPow2 { terms, add, upto })
}

/// What a term of the `heap_shape` line counts ([`ShapeTerm`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShapeCount {
    /// `arg<i> clip <lo> <hi>`: creation atom `i` truncated to an integer as the constructor's `(int)` reads it (0 when
    /// it is absent or a symbol), clipped to `lo..=hi`.
    Arg { arg: usize, lo: i64, hi: i64 },
    /// `words`: the creation atoms that are words of the `words` line giving outlets ([`WordLets::Lets`]), each an
    /// outlet the constructor makes.
    Words,
}

/// One term of the `heap_shape` line (format 11, docs/DESIGN-externals.md 2.3): the heap a creation shape adds past
/// every other heap rule of the descriptor, which were measured at the class's default shape (`fiddle~`'s peaks
/// buffer, 8 bytes a peak out; `sigmund~`'s outlet array, grown by one 16-byte unit for each outlet word past two).
/// The term gives `mul * n + add` bytes for its count `n`, or 0 where that is negative: an upper bound the generator
/// checked at every count it measured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShapeTerm {
    pub count: ShapeCount,
    pub mul: i64,
    pub add: i64,
}

impl ShapeTerm {
    /// The term's count for the creation atoms `args` of a box of `cls`.
    fn count(&self, cls: &ExtClass, args: &[Arg]) -> i64 {
        match self.count {
            ShapeCount::Arg { arg, lo, hi } => {
                let n = match args.get(arg) {
                    Some(Arg::Num(v)) if v.is_finite() => v.trunc().clamp(i64::MIN as f64, i64::MAX as f64) as i64,
                    _ => 0,
                };
                n.clamp(lo, hi)
            }
            ShapeCount::Words => args
                .iter()
                .filter(|a| {
                    matches!(a, Arg::Sym(s) if cls.words.iter().any(|(w, l)| w == s && matches!(l, WordLets::Lets(_))))
                })
                .count() as i64,
        }
    }

    /// The bytes the term adds for the creation atoms `args` of a box of `cls` (an `i128` sum, so no count overflows).
    fn bytes(&self, cls: &ExtClass, args: &[Arg]) -> i128 {
        (i128::from(self.mul) * i128::from(self.count(cls, args)) + i128::from(self.add)).max(0)
    }
}

/// Parse the `heap_shape` value ([`ShapeTerm`]): entries joined by ` ; `, each `arg<i> clip <lo> <hi> heap <rule>` (the
/// rule `const N` or `arg<i> * c [+ d]` of the same atom) or `words heap <rule>` (`const N` or `words * c [+ d]`), with
/// `c` not negative and `lo <= hi`; the `arg` terms ascending by atom, each atom and `words` once.
fn parse_heap_shape(v: &str) -> Result<Vec<ShapeTerm>, Diag> {
    let mut out: Vec<ShapeTerm> = Vec::new();
    for entry in v.split(';').map(str::trim) {
        let t: Vec<&str> = entry.split_whitespace().collect();
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `arg<i> clip <lo> <hi> heap <rule>` or `words heap <rule>`, the rule \
                 `const N` or `<count> * c [+ d]`)",
                entry
            )
        };
        let int = |s: &str| {
            s.parse::<i64>()
                .map_err(|_| diag!("`{}`: `{}` is not an integer", entry, s))
        };
        let (count, var, rule) = match t[..] {
            [a, "clip", lo, hi, "heap", ref rule @ ..] if a.starts_with("arg") => {
                let arg = a[3..].parse::<usize>().map_err(|_| malformed())?;
                let (lo, hi) = (int(lo)?, int(hi)?);
                if lo > hi {
                    return Err(diag!(
                        "`{}`: the clip's lower bound is above its upper one",
                        entry
                    ));
                }
                (ShapeCount::Arg { arg, lo, hi }, a, rule)
            }
            ["words", "heap", ref rule @ ..] => (ShapeCount::Words, "words", rule),
            _ => return Err(malformed()),
        };
        let (mul, add) = match *rule {
            ["const", n] => (0, int(n)?),
            [x, "*", c] if x == var => (int(c)?, 0),
            [x, "*", c, "+", d] if x == var => (int(c)?, int(d)?),
            _ => return Err(malformed()),
        };
        if mul < 0 {
            return Err(diag!(
                "`{}`: the term takes less heap as its count grows",
                entry
            ));
        }
        let key = |c: &ShapeCount| match c {
            ShapeCount::Arg { arg, .. } => *arg,
            ShapeCount::Words => usize::MAX,
        };
        if out.last().is_some_and(|p| key(&p.count) >= key(&count)) {
            return Err(diag!(
                "`{}`: the `arg` terms ascend by atom before the `words` term, each once",
                entry
            ));
        }
        out.push(ShapeTerm { count, mul, add });
    }
    Ok(out)
}

/// One call of a message method of a box, every atom of it a constant, as [`ExtClass::box_heap`] reads it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MsgCall<'a> {
    /// The method's selector.
    pub selector: &'a str,
    /// The message's float atoms.
    pub atoms: &'a [f32],
    /// The call runs at most once in the whole run (the loadbang's, outside any loop or re-entered procedure), so an
    /// `each` rule counts it; any other call it does not.
    pub once: bool,
}

/// The scalar a signal inlet holds before anything reaches it: what the constructor gave it with `pd_float` on the inlet
/// it made (`maximum~ 5` compares with 5 until a signal or a float arrives). Pd reads an unconnected signal inlet as the
/// constant signal of its scalar (`obj_findsignalscalar`, `src/m_obj.c`).
#[derive(Debug, Clone, PartialEq)]
pub struct InletScalar {
    /// The inlet, counted from the main inlet as 0.
    pub inlet: InletIdx,
    /// The creation argument the value is; `None` when the constructor gives the same value whatever the arguments, or
    /// when the value is the last argument (`last`).
    pub arg: Option<usize>,
    /// The value is the last creation argument, whatever its position (`glide~` keeps the last float it reads);
    /// `arg` is `None`.
    pub last: bool,
    /// The value when the argument is absent (the constant, for `arg: None`).
    pub default: f64,
    /// A lower bound the constructor raises a smaller argument to (`downsamp~` keeps its factor at 1 or more).
    pub min: Option<f64>,
    /// The value is the constructor's own, which the descriptor does not say how to compute (`<inlet>=ctor`: `rand.f~`
    /// truncates its arguments): the runtime gives the inlet that value at run time when nothing reaches it. `arg` is
    /// `None`, `last` false and `default` 0.
    pub ctor: bool,
}

/// The `multiout` line: the shapes for which Pd's `dsp` gives the class's signal outlets more than one channel
/// (`signal_setmultiout`), measured by the generator with every signal inlet a mono signal or unconnected. pdlang's
/// signals have one channel, so an instance of such a shape is refused ([`ExtClass::multiout_args_refusal`],
/// [`ExtClass::multiout_msg_refusal`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiOut {
    /// `unconnected=<k>`: the atom-count shapes (`args`, `m:`) are multichannel only while no signal reaches signal
    /// inlet `k` (ELSE's `ffdelay~` takes its channel count from that inlet's signal when one is connected); `None`:
    /// whatever reaches it.
    pub unconnected: Option<usize>,
    /// `vunconnected=<k>`: the same for the value shapes (`arg<i>`, `v:`): ELSE's `brown~` takes its `ch` only with
    /// nothing into its inlet, `dust~` whatever reaches it.
    pub vunconnected: Option<usize>,
    /// `args=<n>`: creation atoms holding more than `n` floats make the output multichannel.
    pub args: Option<usize>,
    /// `m:<selector>=<n>`: a message of that method carrying more than `n` atoms makes the output multichannel, from the
    /// next `dsp` on (the class asks for one with `canvas_update_dsp`), in the order of the line.
    pub methods: Vec<(String, usize)>,
    /// `arg<i>=<n>`: a creation atom `i` whose value is above `n` makes the output multichannel (`repeat~ 4`: Pd's
    /// channel count is the value, truncated), in the order of the line.
    pub arg_values: Vec<(usize, usize)>,
    /// `v:<selector>=<n>`: a message of that method whose first atom's value is above `n` makes the output multichannel
    /// from the next `dsp` on (`white~`'s `ch 2`), in the order of the line.
    pub values: Vec<(String, usize)>,
    /// `f:<flag>=<n>`: creation atoms holding the flag followed by more than `n` floats make the output multichannel
    /// (`wavetable~ -mc 220 330`: one channel per frequency), in the order of the line.
    pub flag_atoms: Vec<(String, usize)>,
}

/// One entry of the `letvalues` line, `arg<i>=<range>[,<range>...]`: the constructor sets the class's lets from the
/// value of float creation atom `i` (ELSE's `xfade~ 2` has five inlets and two outlets), and of the values the
/// generator probed there (a grid of integers and the values just beside each, the atoms before it 1) only those in
/// `ranges` gave the lets of the `inlets` / `outlets` lines, the only ones the lowering builds (`xfade~` `arg0=<2`: Pd
/// truncates the value and makes one channel below 2). An instance whose atom `i` is a float outside them has a
/// `letshapes` row's lets or is refused ([`ExtClass::check_shape`]); one with fewer atoms has the lines' lets.
#[derive(Debug, Clone, PartialEq)]
pub struct LetValues {
    /// The creation atom, counted from 0.
    pub arg: usize,
    /// The ranges of values that give the lines' lets, ascending and disjoint, as the line lists them.
    pub ranges: Vec<LetRange>,
}

/// A range of a `letvalues` entry: `v` (that value), `<b` / `<=b` (no lower bound), `a..<b`, `a..<=b`, `a<..<b` or
/// `a<..<=b`.
#[derive(Debug, Clone, PartialEq)]
pub struct LetRange {
    /// The lower bound and whether it is in the range; `None` for no lower bound.
    pub lo: Option<(f64, bool)>,
    /// The upper bound and whether it is in the range.
    pub hi: (f64, bool),
}

impl LetRange {
    /// Whether the value `x` is in the range.
    pub fn contains(&self, x: f64) -> bool {
        let above = match self.lo {
            None => true,
            Some((a, closed)) => x > a || (closed && x == a),
        };
        let (b, closed) = self.hi;
        above && (x < b || (closed && x == b))
    }

    /// The range as the line writes it (`<2`, `2..<3`).
    fn text(&self) -> String {
        let (b, hc) = self.hi;
        let h = format!("{}{}", if hc { "<=" } else { "<" }, b);
        match self.lo {
            None => h,
            Some((a, true)) if hc && a == b => a.to_string(),
            Some((a, lc)) => format!("{}{}..{}", a, if lc { "" } else { "<" }, h),
        }
    }

    /// The range in words, as a refusal names it (`below 2`, `from 2 to below 3`).
    fn words(&self) -> String {
        let (b, hc) = self.hi;
        let h = if hc { "at most" } else { "below" };
        match self.lo {
            None => format!("{} {}", h, b),
            Some((a, true)) if hc && a == b => a.to_string(),
            Some((a, true)) if hc => format!("from {} to {}", a, b),
            Some((a, true)) => format!("from {} to below {}", a, b),
            Some((a, false)) => format!("above {} and {} {}", a, h, b),
        }
    }

    /// Is every value of the range below every value of `other`?
    fn below(&self, other: &LetRange) -> bool {
        match other.lo {
            None => false,
            Some((a, lc)) => self.hi.0 < a || (self.hi.0 == a && !(self.hi.1 && lc)),
        }
    }

    /// Do the two ranges share a value?
    fn meets(&self, other: &LetRange) -> bool {
        !self.below(other) && !other.below(self)
    }
}

/// The last value of the generator's grid (`ext_descgen.py` `LETVALUE_INTS`): no `letshapes` row reaches above it, since
/// nothing past it was measured.
const LETSHAPE_TOP: f64 = 8.0;

/// One row of the `letshapes` line, `arg<i>=<range> in <lets> out <lets> heap <bytes> [scalars <entries>] [proxies
/// <entries>] [sends <entries>] [outshapes <entries>]`: the lets the constructor makes when the value of the `letvalues` entry's atom is in
/// `range`, a range none of the entry's own ranges meets (ELSE's `xfade~ 2`: five signal inlets, two outlets), and what
/// goes with those lets there, as the generator measured it at the range's points of its grid.
#[derive(Debug, Clone, PartialEq)]
pub struct LetShape {
    /// The values of the row, as the `letvalues` ranges are written.
    pub range: LetRange,
    pub inlets: Vec<Let>,
    pub outlets: Vec<Let>,
    /// The constructor's heap in bytes, the largest measured over the range's points.
    pub heap: u32,
    /// The signal inlets the constructor gave a scalar, by inlet (the `inlet_scalars` grammar over the row's inlets).
    pub inlet_scalars: Vec<InletScalar>,
    /// The proxy inlets, ascending by inlet (the `proxy_inlets` grammar over the row's inlets), each with its `sends`.
    pub proxies: Vec<ProxyInlet>,
    /// What each method sends from the row's outlets, in the order of `methods`; `None` for a class with no `sends` line.
    pub sends: Option<Vec<MethodSends>>,
    /// The messages each outlet of the row sends (the `outshapes` grammar over the row's outlets); empty for a class
    /// with no `outshapes` line.
    pub outshapes: Vec<(usize, Vec<OutShape>)>,
}

/// The lets of one box of a class and what is read with them ([`ExtClass::box_lets`]): its row's
/// ([`ExtClass::letshapes`]) when the value of its `letvalues` atom is in a row's range, else the class's own. Each is
/// a borrow of the row or the class.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxLets<'a> {
    pub inlets: &'a [Let],
    pub outlets: &'a [Let],
    pub inlet_scalars: &'a [InletScalar],
    pub proxies: &'a [ProxyInlet],
    pub sends: Option<&'a [MethodSends]>,
    pub outshapes: &'a [(usize, Vec<OutShape>)],
    /// The heap in bytes of the row, or of the class's creation rule; `None` when the class's heap rules give it
    /// ([`ExtClass::ctor_heap`]).
    pub heap: Option<u64>,
}

/// What one call of a method sends for a float or a list of L floats, by a rule of the closed set the `listsends` line
/// writes (the entry `<selector>=<rule>`); L is 1 for a float.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListKind {
    /// `each:<o>[,<o>...]`: one message of L atoms from each outlet, in that order (ELSE's `ceil`; `sort`'s indices,
    /// then the sorted list).
    Each(Vec<usize>),
    /// `one:<o>|<o>...`: one message of L atoms from one of the outlets, which the values pick at run time
    /// (`routeall`).
    One(Vec<usize>),
    /// `widest:<o>`: one message of max(L, k) atoms from the outlet, k the count of the box's float creation atoms (1
    /// when it has none), or the length of the last message into inlet 1 (`op`'s right operand).
    Widest(usize),
    /// `groups:<a>:<i>`: `unmerge`'s groups. With n the box's outlets less one and g the group size, the float last
    /// written into inlet `inlet`, else creation atom `arg` (0 when absent), truncated and at least 1: outlet n the
    /// atoms past n * g when there are any, then outlets n - 1 down to 0 each the atoms [i * g, min(L, (i + 1) * g)),
    /// none when that is empty.
    Groups { arg: usize, inlet: InletIdx },
    /// `split:<a>:<i>`: ELSE `slice`'s cut at a count. With n the float last written into inlet `inlet`, else creation
    /// atom `arg` (0 when absent), truncated toward zero: a float (L 1) goes out of outlet 0 when n >= 0, else outlet
    /// 1; a longer list, all of it out of outlet 0 when n is 0 or n >= L, else, for 0 < n < L, the atoms [n, L) out of
    /// outlet 1, then [0, n) out of outlet 0; for n < 0, with m = -n, all of it out of outlet 1 when m >= L, else the
    /// atoms [L - m, L) out of outlet 1, then [0, L - m) out of outlet 0.
    Split { arg: usize, inlet: InletIdx },
    /// `deal`: `delace`'s. With n the box's outlets, size = ceil(L / n) and step = ceil(L / size): outlets n - 1 down
    /// to 0 each the atoms i, i + step, ... below L, none when i >= L.
    Deal,
}

impl ListKind {
    /// Does the rule say which atom of the call each atom sent is ([`ListAtom::In`]), so that a name among them is
    /// followed to its outlet?
    pub fn names_atoms(&self) -> bool {
        matches!(
            self,
            ListKind::Groups { .. } | ListKind::Split { .. } | ListKind::Deal
        )
    }
}

/// One entry of the `listsends` line (format 13), `<selector>=<rule>[@0=<outlet>:<atoms>]`: what a call of the method
/// `selector` (`float` or `list`) sends, for a class that sends the list it got ([`ExtClass::sends_the_list_it_got`]),
/// as the generator measured it over lists of every length it sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListRule {
    pub selector: String,
    pub kind: ListKind,
    /// The `@0=<o>:<k>` suffix: an empty list sends one message of k atoms from outlet o (`quantizer`'s empty list,
    /// `fold`'s last value). `None`: the rule's calls are of L >= 1, and an empty list sends nothing the rule gives.
    pub empty: Option<(usize, usize)>,
}

/// One atom of a message a call sends ([`ListRule::calls`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListAtom {
    /// The atom of the call's list at this index (from 0), sent on as it came (`unmerge`, `delace`).
    In(usize),
    /// A value the class makes (`ceil` of an atom, `op`'s result, an empty list's float).
    Made,
}

impl ListRule {
    /// The messages one call of the rule's method sends into a box of `cls` with the creation atoms `args`, for a
    /// float (`l` 1) or a list of `l` floats, in Pd's order, each its outlet and atoms; `writes` are the messages the
    /// queue knows were sent into the box's inlets before the call, each (inlet, floats), in their order (the last one
    /// into an inlet is the inlet's value). For a `one:` rule the messages are the alternatives, one per outlet of the
    /// entry the box has, of which a call sends one. An empty list sends the `@0` suffix's message, or nothing. Refused:
    /// `groups` and `split` on a box of fewer than two outlets, `deal` on a box with no outlet or a symbol creation atom
    /// (`delace -z` pads its lists, which the rule does not give), an outlet of an `each`, `widest` or `@0` entry past
    /// the box's outlets, and a `one` entry none of whose outlets the box has. The box's outlets are its `variadic
    /// table` row's when one matches its atoms (`routeall 1 2` has three), else [`ExtClass::box_outlets`].
    pub fn calls(
        &self,
        cls: &ExtClass,
        args: &[Arg],
        l: usize,
        writes: &[(usize, &[f32])],
    ) -> Result<Vec<(usize, Vec<ListAtom>)>, &'static str> {
        let n_out = match cls.table_row(args) {
            Some(row) => row.outlets.len(),
            None => cls.box_outlets(args).len(),
        };
        let made = |k: usize| vec![ListAtom::Made; k];
        let last_write = |inlet: InletIdx| {
            writes
                .iter()
                .rev()
                .find(|(i, _)| *i == inlet.index())
                .map(|(_, v)| *v)
        };
        // the float last written into `inlet`, else creation atom `arg`, else 0
        let count = |arg: usize, inlet: InletIdx| match last_write(inlet).and_then(|v| v.first()) {
            Some(f) => *f as f64,
            None => match args.get(arg) {
                Some(Arg::Num(x)) => *x as f32 as f64,
                _ => 0.0,
            },
        };
        let fixed = |os: &[usize]| -> Result<(), &'static str> {
            if os.iter().any(|o| *o >= n_out) {
                return Err("an outlet of the entry is past the box's outlets");
            }
            Ok(())
        };
        if l == 0 {
            return match self.empty {
                Some((o, k)) => {
                    fixed(&[o])?;
                    Ok(vec![(o, made(k))])
                }
                None => Ok(Vec::new()),
            };
        }
        let range = |a: usize, b: usize| (a..b).map(ListAtom::In).collect::<Vec<_>>();
        match &self.kind {
            ListKind::Each(os) => {
                fixed(os)?;
                Ok(os.iter().map(|o| (*o, made(l))).collect())
            }
            ListKind::One(os) => {
                // the outlets of the entry the box has: a box of fewer outlets than the widest picks among its own
                let alt: Vec<_> = os
                    .iter()
                    .filter(|o| **o < n_out)
                    .map(|o| (*o, made(l)))
                    .collect();
                if alt.is_empty() {
                    return Err("an outlet of the entry is past the box's outlets");
                }
                Ok(alt)
            }
            ListKind::Widest(o) => {
                fixed(&[*o])?;
                let k = match last_write(InletIdx::new(1)) {
                    Some(v) => v.len(),
                    None => args
                        .iter()
                        .filter(|a| matches!(a, Arg::Num(_)))
                        .count()
                        .max(1),
                };
                Ok(vec![(*o, made(l.max(k)))])
            }
            ListKind::Groups { arg, inlet } => {
                if n_out < 2 {
                    return Err("`groups` needs a box of two or more outlets");
                }
                let n = n_out - 1;
                let s = count(*arg, *inlet);
                // a group past the list holds it all: the size is clipped there before it is a count
                let g = if s >= 1.0 {
                    s.trunc().min(l as f64) as usize
                } else {
                    1
                };
                let mut msgs = Vec::new();
                if l > n * g {
                    msgs.push((n, range(n * g, l)));
                }
                for i in (0..n).rev() {
                    let (a, b) = (i * g, l.min((i + 1) * g));
                    if a < b {
                        msgs.push((i, range(a, b)));
                    }
                }
                Ok(msgs)
            }
            ListKind::Split { arg, inlet } => {
                if n_out < 2 {
                    return Err("`split` needs a box of two or more outlets");
                }
                // C's `(int)` of the float: toward zero
                let n = count(*arg, *inlet).trunc() as i64;
                let l64 = l as i64;
                if l == 1 {
                    return Ok(vec![(usize::from(n < 0), range(0, 1))]);
                }
                // the atoms [cut, L) out of outlet 1, then [0, cut) out of outlet 0; an empty part sends nothing
                let cut = match n {
                    0 => l,
                    n if n > 0 => n.min(l64) as usize,
                    n => (l64 + n).max(0) as usize,
                };
                Ok([(1, range(cut, l)), (0, range(0, cut))]
                    .into_iter()
                    .filter(|(_, a)| !a.is_empty())
                    .collect())
            }
            ListKind::Deal => {
                if args.iter().any(|a| matches!(a, Arg::Sym(_))) {
                    return Err(
                        "`deal` does not give the lists of a box with a symbol creation atom",
                    );
                }
                let n = n_out;
                if n == 0 {
                    return Err("`deal` needs a box with an outlet");
                }
                let size = l.div_ceil(n);
                let step = l.div_ceil(size);
                Ok((0..n.min(l))
                    .rev()
                    .map(|i| (i, (i..l).step_by(step).map(ListAtom::In).collect()))
                    .collect())
            }
        }
    }
}

/// A message atom as the compiler knows it when it checks a `multiout` value entry: its value at compile time, or
/// `None` for one only the running patch knows (a `$1` of a counter's float).
pub(super) type AtomValue = Option<f32>;

/// How many messages one call of a method sends from one outlet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SendCount {
    /// At most this many (at least 1).
    Bounded(u32),
    /// A number that depends on the state the object holds (`flush`'s `bang` ends every note held).
    Unbounded,
}

/// The messages one call of a method sends, from the outlets that send any: the descriptor's `sends` entry
/// `<selector>=<outlet>:<count>[,...]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MethodSends {
    /// The selector, as in `methods`.
    pub selector: String,
    /// The outlets the method sends from, ascending, each with the most messages one call sends from it. Empty for a
    /// method that sends nothing (`<selector>=none`).
    pub outlets: Vec<(OutletIdx, SendCount)>,
}

impl MethodSends {
    /// The most messages one call of the method sends in all: the outlets' counts added (an upper bound, for a method
    /// that sends from one outlet or another on each call); `None` when an outlet's count is unbounded.
    pub fn total(&self) -> Option<u32> {
        let mut sum = 0u32;
        for (_, c) in &self.outlets {
            match c {
                SendCount::Bounded(n) => sum = sum.saturating_add(*n),
                SendCount::Unbounded => return None,
            }
        }
        Some(sum)
    }
}

/// An inlet made by `inlet_new(.., proxy, 0, 0)` with `proxy` another object the instance owns (a struct inside it or a
/// block of its heap): Pd's inlet forwards every message to the proxy as it is, and the proxy's class answers it
/// (`src/m_obj.c` `inlet_bang` .. `inlet_anything`). The descriptor's `proxy_inlets` entry
/// `<inlet>=<class>:<method>,<method>...`; the inlet's `inlets` token is `c`.
#[derive(Debug, Clone, PartialEq)]
pub struct ProxyInlet {
    /// The inlet, counted as in `inlets`.
    pub inlet: InletIdx,
    /// The name the proxy's class was made with (`changed proxy`), which Pd's `no method for` post names.
    pub class: String,
    /// The proxy class's methods, as `methods` lists the box class's.
    pub methods: Vec<String>,
    /// What each method sends (the `sends` line's `<inlet>:<selector>` entries, in the order of `methods`); `None` when
    /// the descriptor has no `sends` line.
    pub sends: Option<Vec<MethodSends>>,
}

/// The kind of creation atom a `variadic table` row has at a position of its `[...]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowAtom {
    Float,
    Symbol,
    /// `*` (format 24): a float or a symbol, the lets and all that goes with them measured the same for both (`routeall`).
    Any,
}

impl RowAtom {
    fn takes(self, a: &Arg) -> bool {
        match self {
            RowAtom::Float => matches!(a, Arg::Num(_)),
            RowAtom::Symbol => matches!(a, Arg::Sym(_)),
            RowAtom::Any => true,
        }
    }

    /// Is there an atom both kinds take?
    fn meets(self, other: RowAtom) -> bool {
        self == other || self == RowAtom::Any || other == RowAtom::Any
    }
}

/// The lets of a row of values or atoms, with what the lowering reads beside them ([`parse_row_lets`]); each field is as
/// [`LetShape`]'s.
#[derive(Debug, Clone, PartialEq)]
pub struct RowLets {
    pub inlets: Vec<Let>,
    pub outlets: Vec<Let>,
    pub heap: u32,
    pub inlet_scalars: Vec<InletScalar>,
    pub proxies: Vec<ProxyInlet>,
    pub sends: Option<Vec<MethodSends>>,
    pub outshapes: Vec<(usize, Vec<OutShape>)>,
}

/// One row of a `variadic table` descriptor: the lets the constructor made for one probed creation-argument vector.
/// An instance whose arguments match a row (their count and, position by position, their kind: [`ExtClass::check_shape`])
/// has that row's lets.
#[derive(Debug, Clone, PartialEq)]
pub struct ShapeRow {
    /// The kinds of the probed vector's atoms (`[-]`: no argument).
    pub args: Vec<RowAtom>,
    pub inlets: Vec<Let>,
    /// The outlets as measured; a `c:list` with no length is a list outlet whose length was measured only at the
    /// vectors of the descriptor's own `outlets` line.
    pub outlets: Vec<Let>,
    /// The row's own heap, scalars, proxies, sends and shapes, with its lets again (format 24): what a box of lets other
    /// than the lines' is built from ([`ExtClass::box_lets`]). `None` for a row that gives its lets alone.
    pub lets: Option<RowLets>,
}

/// One validated descriptor.
#[derive(Debug, Clone, PartialEq)]
pub struct ExtClass {
    /// The class name as a patch writes it.
    pub name: String,
    /// The C symbol of the class's setup function.
    pub setup: String,
    /// Where the vendored source comes from (the descriptor's `library` value, verbatim).
    pub library: String,
    /// The constructor's argument types, in order.
    pub creation: Vec<CreationType>,
    pub inlets: Vec<Let>,
    pub outlets: Vec<Let>,
    /// The selectors of the class's methods (`dsp` and the other `A_CANT` ones included).
    pub methods: Vec<String>,
    /// `class_new`'s `size` argument, the bytes of the object struct.
    pub size: u32,
    /// The heap of the constructor and `dsp`.
    pub heap_ctor: SizeRule,
    /// The audited cap of what a message allocates.
    pub heap_msg: u32,
    /// The `clock_new` calls the constructor makes.
    pub clocks: u32,
    /// Whether `perform` sends a message out of an outlet.
    pub emits_from_perform: bool,
    /// The signal inlets the constructor gave a scalar, by inlet; empty when it gives none.
    pub inlet_scalars: Vec<InletScalar>,
    /// What each method sends (the `sends` line, one entry per method in the order of `methods`); `None` when the
    /// descriptor has no such line (the writer emits it for control classes).
    pub sends: Option<Vec<MethodSends>>,
    /// What the `loadbang` method sends when Pd calls it with `LB_CLOSE` (the `close_sends` line, `loadbang=<outlet>:
    /// <count>[,...]`); `None` when the descriptor has no such line, the call sending nothing. Pd makes that call to each
    /// box of a sub-patch or an abstraction when it closes (`canvas_closebang`, src/g_canvas.c at f009fd8d, from
    /// `glist_delete`), never to a box of the root canvas; pdlang builds no close-time call, so a box of such a class
    /// is refused off the root canvas (`ext_q::ext_boxes`).
    pub close_sends: Option<MethodSends>,
    /// The proxy inlets, ascending by inlet; empty for a class with none.
    pub proxies: Vec<ProxyInlet>,
    /// The `variadic table` rows, the first one the `inlets` / `outlets` lines; empty for `variadic none`, a class whose
    /// lets are the same whatever its arguments.
    pub table: Vec<ShapeRow>,
    /// The multichannel shapes (the `multiout` line); `None` when the descriptor has no such line.
    pub multiout: Option<MultiOut>,
    /// The creation values that give the lines' lets (the `letvalues` line), ascending by atom; empty when the
    /// descriptor has no such line.
    pub letvalues: Vec<LetValues>,
    /// The `letshapes` line (format 12): the lets at the values of the `letvalues` entry's atom that its ranges leave
    /// out, ascending by range, for a class whose `letvalues` line has one entry ([`ExtClass::box_lets`]); empty when the
    /// descriptor has no such line.
    pub letshapes: Vec<LetShape>,
    /// The `listsends` line (format 13): what a float or a list of any length sends, one rule per method, in the
    /// line's order ([`ExtClass::list_sends`]); empty when the descriptor has no such line.
    pub listsends: Vec<ListRule>,
    /// The `symatoms` line (format 15): per method, in the line's order, the atoms of its message (0 the first
    /// argument; for the `anything` slot 0 is the selector) at which the generator measured a name the method takes as
    /// a float-only call ([`ExtClass::symbol_atoms`]); empty when the descriptor has no such line.
    pub symatoms: Vec<(String, Vec<usize>)>,
    /// The `outshapes` line (format 16): per outlet that sends, ascending, the messages the generator measured it
    /// sending, each a selector and its atoms ([`OutShape`]), in the order the class first sent them; empty when the
    /// descriptor has no such line (docs/DESIGN-externals.md 2.13). A box at a value of a `letshapes` row has the
    /// row's instead ([`LetShape::outshapes`], [`ExtClass::box_lets`]).
    pub outshapes: Vec<(usize, Vec<OutShape>)>,
    /// The `echoparts` line (format 19): the outlets, ascending, each of whose messages on a method call is a part of
    /// the message the call got. That message is its atoms with the selector first (`list 1 2 -b 3`), a part a run of
    /// them that starts at the selector or a symbol atom and ends before a symbol atom or at the end, sent under its
    /// first atom as the selector (ELSE's `break`). `*` (format 21) is every outlet of every box, those of the
    /// `letshapes` rows too (`robin`). Empty when the descriptor has no such line.
    pub echoparts: Vec<usize>,
    /// The `echoparts` line's `whole` (format 21): each of those messages is the call's message whole, a `list` of one
    /// atom or none as it is or as the float, symbol or bang it stands for (`router`, `robin`). Beside a `listsends`
    /// entry of the `list` method (format 23; `routeall`) the line is of every outlet, and that entry's rule is read
    /// for a list of two or more floats alone.
    pub echowhole: bool,
    /// The `stored` line (format 20): the outlets that send a message an earlier call kept ([`Stored`]); `None` when
    /// the descriptor has no such line.
    pub stored: Option<Stored>,
    /// The heap each method that allocates past the constructor takes (the `msgheap` line), in the order of `methods`;
    /// empty when the descriptor has no such line. A box's heap is these rules over its constant messages
    /// ([`ExtClass::box_heap`]).
    pub msgheap: Vec<MsgHeap>,
    /// What each measured creation flag does (the `flags` line), in the line's order; empty when the descriptor has no
    /// such line.
    pub flags: Vec<CtorFlag>,
    /// The heap of two of those flags given together (the line's `pair` entries), in the line's order.
    pub flag_pairs: Vec<FlagPair>,
    /// The heap each sizing creation atom takes (the `heap_args` line), ascending by atom; empty when the descriptor
    /// has no such line.
    pub heap_args: Vec<ArgHeap>,
    /// The `heap_sr` line: the bytes the heap `heap_ctor` gives grows by per [`MsgHeap::SR`] of sample rate above
    /// [`MsgHeap::SR`] (a buffer of a default duration, `ms * sr / 1000` samples); 0 when the descriptor has no such
    /// line ([`ExtClass::ctor_heap`]).
    pub heap_sr: u32,
    /// The `tables` line, `creation` or `creation ch`: the class reads the Pd tables its creation atoms name (ELSE's
    /// `buffer.c`), which the module registers with the runtime at init ([`ExtClass::table_names`]); false when the
    /// descriptor has no such line.
    pub tables: bool,
    /// The `tables` line's `ch`: the class passes a channel its creation atoms give to `buffer_init` (`-ch <k>`, or a
    /// float after the name: ELSE's `tabreader~`), which picks the table `<k-1>-<name>`; without it the class passes
    /// channel 0 and reads the name alone (`shaper~`, `wavetable~`: a float after the name is a parameter).
    pub table_channel: bool,
    /// The selectors of the methods whose one argument is a symbol (`set(s)` on the `methods` line), in its order.
    pub symbol_methods: Vec<String>,
    /// The triggers of a heap leak (the `leaks` line), in its order; empty when the descriptor has no such line.
    pub leaks: Vec<Leak>,
    /// The `needs` line: what the class reads and its setup does not make; `None` when the descriptor has no such line.
    pub needs: Option<Needs>,
    /// The `heap_pow2` line: the constructor's heap as a sum over two flags' floats, in place of `heap_ctor`'s rule;
    /// `None` when the descriptor has no such line.
    pub heap_pow2: Option<HeapPow2>,
    /// The `tables method <selector>` line (format 10): the class reads a Pd table only in that method, which a message
    /// names: with no table atoms (`sigmund~`'s `list`) a message calling it is refused ([`ExtClass::message_refusal`]).
    pub table_method: Option<String>,
    /// The `tables method <selector> atoms <k>...` line's atoms (format 14): the positions of the method's message that
    /// name the tables it reads, measured by the generator on its probe tables (`pique`'s `list`: 1 and 2); empty when
    /// the line has none. A constant name is admitted at each ([`ExtClass::symbol_atoms`]).
    pub table_atoms: Vec<usize>,
    /// The `aliases` line (format 10): the class's other box names (`class_addcreator`), each a name [`ext_class`]
    /// finds the class by (`[fiddle]`).
    pub aliases: Vec<String>,
    /// The `fft_points` line (format 10): the class calls Pd's FFT, at the transform sizes it gives
    /// ([`ExtClass::fft_points`]); `None` when the descriptor has no such line.
    pub fft: Option<FftPoints>,
    /// The `words` line (format 10), `<word>=<let>,... | <word>=refused ...`: the creation words that choose the
    /// outlets (`sigmund~ peaks env`), each with the outlets an instance of that word alone has ([`WordLets`];
    /// [`ExtClass::words_refusal`]); empty when the descriptor has no such line.
    pub words: Vec<(String, WordLets)>,
    /// The `heap_shape` line (format 11): the heap the creation shapes add past the other rules ([`ShapeTerm`]); empty
    /// when the descriptor has no such line.
    pub heap_shape: Vec<ShapeTerm>,
}

/// What one creation word of the `words` line gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordLets {
    /// The outlets an instance of the word alone has.
    Lets(Vec<Let>),
    /// Outlets the generator wrote as created that no `outlets` line holds (`c:list`, a list outlet whose lengths it
    /// did not measure): a box with the word is refused.
    Other(String),
    /// `refused`: the generator's manifest refuses the word.
    Refused,
}

/// Parse the `words` value ([`ExtClass::words`]): entries `<word>=<let>,...` or `<word>=refused`, each word once.
fn parse_words(v: &str) -> Result<Vec<(String, WordLets)>, Diag> {
    let mut out: Vec<(String, WordLets)> = Vec::new();
    for entry in v.split_whitespace() {
        let Some((w, lets)) = entry.split_once('=') else {
            return Err(diag!(
                "malformed entry `{}` (expected `<word>=<let>,...` or `<word>=refused`)",
                entry
            ));
        };
        let w = unescape_selector(w)?;
        if out.iter().any(|(x, _)| *x == w) {
            return Err(diag!("the word `{}` is listed twice", w));
        }
        let lets = match lets {
            "refused" => WordLets::Refused,
            _ => match lets
                .split(',')
                .map(|t| parse_let(t, true, false))
                .collect::<Result<Vec<_>, _>>()
            {
                Ok(l) => WordLets::Lets(l),
                Err(_)
                    if lets
                        .split(',')
                        .all(|t| t.starts_with("c:") || t.starts_with("s:")) =>
                {
                    WordLets::Other(lets.to_string())
                }
                Err(e) => return Err(e),
            },
        };
        out.push((w, lets));
    }
    Ok(out)
}

impl ExtClass {
    /// The refusal of creation atoms holding a word of the `words` line ([`ExtClass::words`]) that the line refuses, or
    /// one whose outlets the line does not give (`sigmund~ peaks`, a list outlet of a length it did not measure);
    /// `None` when the atoms hold no such word: words that give their outlets build with those
    /// ([`ExtClass::box_outlets`]).
    pub fn words_refusal(&self, args: &[Arg]) -> Option<String> {
        for (i, a) in args.iter().enumerate() {
            let Arg::Sym(s) = a else { continue };
            let Some((w, lets)) = self.words.iter().find(|(w, _)| w == s) else {
                continue;
            };
            match lets {
                WordLets::Lets(_) => {}
                WordLets::Other(_) => return Some(self.words_lets_refusal(args)),
                WordLets::Refused => {
                    return Some(format!(
                        "`{}` has the creation word `{}` at creation argument {}, which its descriptor's `words` line \
                         refuses, so it is not lowered in libpd / pdlang mode",
                        self.call(args),
                        w,
                        i
                    ))
                }
            }
        }
        None
    }

    fn words_lets_refusal(&self, args: &[Arg]) -> String {
        format!(
            "`{}`: its creation words give `{}` other outlets than its `outlets` line (`{}`, its descriptor's `words` \
             line), so it is not lowered in libpd / pdlang mode",
            self.call(args),
            self.name,
            lets_text(&self.inlets, &self.outlets)
        )
    }
}

/// The `fft_points` line, `<rule> [; arg<i> <rule> within LO HI]... [; <flag> <rule> within LO HI]... [; <selector>
/// message [arg<i>]]...` (format 10): the generator measured the largest transform an instance runs (in Ooura's count,
/// the size the runtime's `pdlang_ext_fft_points` takes) over the creation vectors (`rule`, as `heap_ctor`'s; with no
/// sizing atom), over a creation atom that sizes it between the values it measured (`atoms`, `fiddle~ 2048`), over each
/// creation flag's float between the values it measured (`flags`), and the float methods whose message moves it at
/// run time (`methods`, each with the atom it sizes the transform as, when the generator measured that it does and
/// takes no heap at a smaller value: `fiddle~`'s `npoints`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FftPoints {
    pub rule: SizeRule,
    pub atoms: Vec<FftAtom>,
    pub flags: Vec<FftFlag>,
    pub methods: Vec<(String, Option<usize>)>,
}

/// An atom entry of the `fft_points` line: the transform over the creation atom `arg` (`rule`, reading it), measured
/// from `lo` to `hi`; a box without the atom takes the line's first rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FftAtom {
    pub arg: usize,
    pub rule: SizeRule,
    pub lo: u32,
    pub hi: u32,
}

/// A flag entry of the `fft_points` line: the transform over the float after `flag` (`arg0` of `rule`), measured from
/// `lo` to `hi`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FftFlag {
    pub flag: String,
    pub rule: SizeRule,
    pub lo: u32,
    pub hi: u32,
}

/// The creation atom an `fft_points` entry's first word names, `arg<i>`; `None` for any other word.
fn fft_atom_word(w: &str) -> Option<usize> {
    w.strip_prefix("arg")
        .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|d| d.parse().ok())
}

/// Parse the `fft_points` value ([`FftPoints`]): the first entry a size rule, then atom entries (each atom once, when
/// the first rule is a constant), flag entries (each flag once) and `<selector> message [arg<i>]` entries naming float
/// methods of `methods` (an `arg<i>` one of the atom entries).
fn parse_fft_points(v: &str, methods: &[String]) -> Result<FftPoints, Diag> {
    let mut entries = v.split(';').map(str::trim);
    let rule = SizeRule::parse(entries.next().unwrap_or(""))?;
    let mut atoms: Vec<FftAtom> = Vec::new();
    let (mut flags, mut msgs): (Vec<FftFlag>, Vec<(String, Option<usize>)>) =
        (Vec::new(), Vec::new());
    for entry in entries {
        let t: Vec<&str> = entry.split_whitespace().collect();
        if let [sel, "message", rest @ ..] = t.as_slice() {
            let sel = unescape_selector(sel)?;
            if !methods.contains(&sel) || msgs.iter().any(|(m, _)| *m == sel) {
                return Err(diag!(
                    "`{}`: `{}` is not a method of the class, or is listed twice",
                    entry,
                    sel
                ));
            }
            let arg = match rest {
                [] => None,
                [w] => match fft_atom_word(w).filter(|i| atoms.iter().any(|a| a.arg == *i)) {
                    Some(i) => Some(i),
                    None => {
                        return Err(diag!(
                            "`{}`: `{}` is not `arg<i>` of an atom entry before it",
                            entry,
                            w
                        ))
                    }
                },
                _ => {
                    return Err(diag!(
                        "malformed entry `{}` (expected `<selector> message [arg<i>]`)",
                        entry
                    ))
                }
            };
            msgs.push((sel, arg));
            continue;
        }
        let n = t.len();
        if n < 5 || t[n - 3] != "within" {
            return Err(diag!(
                "malformed entry `{}` (expected `arg<i> <rule> within LO HI`, `<flag> <rule> within LO HI` or \
                 `<selector> message [arg<i>]`)",
                entry
            ));
        }
        let rule_of = || {
            SizeRule::parse(&t[1..n - 3].join(" ")).map_err(|e| diag!("`{}`: {}", entry, e.text()))
        };
        let num = |s: &str| {
            s.parse::<u32>()
                .map_err(|_| diag!("`{}`: `{}` is not a non-negative integer", entry, s))
        };
        let (lo, hi) = (num(t[n - 2])?, num(t[n - 1])?);
        if lo > hi {
            return Err(diag!("`{}`: the range {}..{} is empty", entry, lo, hi));
        }
        if let Some(arg) = fft_atom_word(t[0]) {
            let r = rule_of()?;
            if !matches!(rule, SizeRule::Const(_))
                || !flags.is_empty()
                || atoms.iter().any(|a| a.arg == arg)
                || matches!(r, SizeRule::Count { .. })
                || matches!(r, SizeRule::Affine { arg: a, .. } if a != arg)
            {
                return Err(diag!(
                    "`{}`: an atom entry follows a `const N` first rule, before the flags, each atom once, its rule \
                     `const N` or reading `arg{}`",
                    entry,
                    arg
                ));
            }
            atoms.push(FftAtom {
                arg,
                rule: r,
                lo,
                hi,
            });
            continue;
        }
        let flag = unescape_selector(t[0])?;
        if !is_flag_word(&flag) || flags.iter().any(|f| f.flag == flag) {
            return Err(diag!(
                "`{}`: `{}` is not a flag `-<word>`, or is listed twice",
                entry,
                flag
            ));
        }
        let rule = rule_of()?;
        if !matches!(rule, SizeRule::Const(_) | SizeRule::Affine { arg: 0, .. }) {
            return Err(diag!(
                "`{}`: a flag's rule is `const N` or reads `arg0`, the float after the flag",
                entry
            ));
        }
        flags.push(FftFlag { flag, rule, lo, hi });
    }
    Ok(FftPoints {
        rule,
        atoms,
        flags,
        methods: msgs,
    })
}

/// The text of the refusal of a `sigmund~` box whose analysis size the compiler cannot bound: a flag's float outside
/// the measured range, or a message that sets the size at run time.
const FFT_REFUSAL: &str =
    "the FFT tables are sized when the patch starts, so it is not lowered in libpd / pdlang mode";

impl ExtClass {
    /// The heap bytes the runtime's FFT tables of `npoints` points take (`pdlang_ext_fft_bytes`,
    /// `externals/extrt/extrt.c`): 0 below 4 points; one 16-byte record, then `n` doubles of buffer, `n / 2` of cosines
    /// and `2 + 2^(ilog2(n) / 2)` ints of bit-reversal table for `n` the power of two at or below `npoints`, in whole
    /// 16-byte units.
    pub fn fft_bytes(npoints: u32) -> u64 {
        if npoints < 4 {
            return 0;
        }
        let l = 31 - npoints.leading_zeros();
        let n = 1u64 << l;
        (16 + n * 8 + n / 2 * 8 + 4 * (2 + (1u64 << (l / 2)))).div_ceil(16) * 16
    }

    /// The points of the FFT tables a box of the class with these creation atoms needs (in Ooura's count, what
    /// `pdlang_ext_fft_points` takes): the `fft_points` rule over the atoms, the rule of an atom entry in its place when
    /// the box has that atom, or larger, the rule of each of its flags the atoms hold over the float after it (a flag
    /// given twice read at its larger float); 0 for a class with no such line. A flag with no float after it, or a
    /// float outside the range the rule was measured over, is refused by name, and so is a sizing atom outside its
    /// entry's range (Pd posts an error for `fiddle~ 100` and takes its default) or a symbol there.
    pub fn fft_points(&self, args: &[Arg]) -> Result<u32, Diag> {
        let Some(fft) = &self.fft else { return Ok(0) };
        let mut most = match fft.rule {
            SizeRule::Const(n) => u32::try_from(n).unwrap_or(0),
            _ => fft.rule.eval(args)?,
        };
        for a in &fft.atoms {
            match args.get(a.arg) {
                None => {}
                Some(Arg::Num(v)) if (f64::from(a.lo)..=f64::from(a.hi)).contains(v) => {
                    most = a.rule.eval(args)?;
                }
                Some(other) => {
                    return Err(diag!(
                        "`{}` has {} at creation argument {}: the analysis size of `{}` was measured for {} to {} \
                         only (its descriptor's `fft_points` line), so it is not lowered in libpd / pdlang mode",
                        self.call(args),
                        match other {
                            Arg::Num(v) => format!("{}", v),
                            Arg::Sym(s) => format!("the symbol `{}`", s),
                        },
                        a.arg,
                        self.name,
                        a.lo,
                        a.hi
                    )
                    .code(Code::ClassNotLowered))
                }
            }
        }
        for f in &fft.flags {
            for (i, _) in args
                .iter()
                .enumerate()
                .filter(|(_, a)| matches!(a, Arg::Sym(s) if *s == f.flag))
            {
                let v = match args.get(i + 1) {
                    Some(Arg::Num(v)) if (f64::from(f.lo)..=f64::from(f.hi)).contains(v) => *v,
                    other => {
                        return Err(diag!(
                            "`{}` has the flag `{}` with {} at creation argument {}: the analysis size of `{}` was \
                             measured for {} to {} only (its descriptor's `fft_points` line) and {}",
                            self.call(args),
                            f.flag,
                            match other {
                                Some(Arg::Num(v)) => format!("{} after it", v),
                                Some(Arg::Sym(s)) => format!("`{}` after it", s),
                                None => "nothing after it".to_string(),
                            },
                            i,
                            self.name,
                            f.lo,
                            f.hi,
                            FFT_REFUSAL
                        )
                        .code(Code::ClassNotLowered))
                    }
                };
                most = most.max(f.rule.eval(&[Arg::Num(v)])?);
            }
        }
        Ok(most)
    }

    /// The atoms of a message of the method `selector` (0 the first argument; for the `anything` slot 0 is the
    /// selector) at which a constant symbol is admitted, ascending: the union of the `tables method` line's table atoms
    /// ([`ExtClass::table_atoms`]) when that is the method and the method's `symatoms` entry
    /// ([`ExtClass::symatoms`]); none for a method of neither (docs/DESIGN-externals.md 2.12).
    pub fn symbol_atoms(&self, selector: &str) -> Vec<usize> {
        let mut atoms = if self.table_method.as_deref() == Some(selector) {
            self.table_atoms.clone()
        } else {
            Vec::new()
        };
        if let Some((_, ks)) = self.symatoms.iter().find(|(s, _)| s == selector) {
            atoms.extend(ks);
            atoms.sort_unstable();
            atoms.dedup();
        }
        atoms
    }

    /// The refusal of a message into a box of the class that calls the method `selector`: the `tables method` line's
    /// when the line names no table atoms (it reads a table named at run time; with them the names are the message's
    /// constants, [`ExtClass::symbol_atoms`]) or a method of the `fft_points` line's `message` entries (it sets the
    /// analysis size at run time), but for an entry that sizes the transform as a creation atom does (`npoints message
    /// arg0`) a message of `atoms` whose first is a constant within that atom's entry, sizing a transform no larger
    /// than the box's own (creation atoms `args`): the generator measured that such a message needs neither more FFT
    /// tables nor more heap than the box. `None` for every other method.
    pub fn message_refusal(
        &self,
        selector: &str,
        atoms: &[AtomValue],
        args: &[Arg],
    ) -> Option<String> {
        if self.table_method.as_deref() == Some(selector) {
            if !self.table_atoms.is_empty() {
                // the names are the message's constants ([`ExtClass::symbol_atoms`]); a table atom only the running
                // patch knows, or a table written at run time, is refused by `ext_q`'s `table_atoms_refusal`
                return None;
            }
            return Some(format!(
                "`{}`: the `{}` method reads a table named at run time, which is not built",
                self.name, selector
            ));
        }
        if let Some(why) = self.refused_method(selector, atoms) {
            return Some(why);
        }
        let fft = self.fft.as_ref()?;
        let (_, arg) = fft.methods.iter().find(|(m, _)| m == selector)?;
        let Some(i) = *arg else {
            return Some(format!(
                "`{}`: a `{}` message sets the analysis size at run time, and {}",
                self.name, selector, FFT_REFUSAL
            ));
        };
        let entry = fft.atoms.iter().find(|a| a.arg == i)?;
        let own = self.fft_points(args).ok();
        let why = match atoms.first() {
            Some(Some(x)) if (f64::from(entry.lo)..=f64::from(entry.hi)).contains(&f64::from(*x)) => {
                let mut at = vec![Arg::Num(0.0); i];
                at.push(Arg::Num(f64::from(*x)));
                match (entry.rule.eval(&at).ok(), own) {
                    (Some(p), Some(own)) if p <= own => return None,
                    (Some(p), Some(own)) => format!(
                        "a `{} {}` message sets the analysis size of `{}` to {} points, past the box's own {}",
                        selector,
                        x,
                        self.call(args),
                        p,
                        own
                    ),
                    _ => format!("a `{} {}` message sets the analysis size at run time", selector, x),
                }
            }
            Some(Some(x)) => format!(
                "a `{} {}` message sets the analysis size of `{}` outside the {} to {} points it was measured for \
                 (its descriptor's `fft_points` line)",
                selector,
                x,
                self.call(args),
                entry.lo,
                entry.hi
            ),
            _ => format!(
                "a `{}` message whose value only the running patch knows sets the analysis size of `{}` at run time",
                selector,
                self.call(args)
            ),
        };
        Some(format!("`{}`: {}, and {}", self.name, why, FFT_REFUSAL))
    }
}

/// The `needs` line, `<function> <class>...` (docs/DESIGN-externals.md 2.3): the class reads what a function of its
/// library's shared code makes (ELSE's `init_sine_table`, buffer.c's sine table) and its own setup and constructor never
/// call it; the listed classes' code does. Pd links a library's classes into one binary, so a box of one of them makes
/// it for every class; with none in the patch the class reads a null table and crashes Pd.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Needs {
    /// The function that makes it.
    pub function: String,
    /// The classes whose code calls it, a box of any of which makes it.
    pub makers: Vec<String>,
}

impl ExtClass {
    /// The refusal of a box of the class in a patch whose C external boxes are of the classes `classes`: the class
    /// `needs` what none of them makes ([`Needs`]).
    pub fn needs_refusal(&self, classes: &[&str]) -> Option<String> {
        let n = self.needs.as_ref()?;
        if n.makers.iter().any(|m| classes.contains(&m.as_str())) {
            return None;
        }
        let shown: Vec<String> = n
            .makers
            .iter()
            .take(3)
            .map(|m| format!("`{}`", m))
            .collect();
        Some(format!(
            "`{}` reads the table `{}` makes (its descriptor's `needs` line), which its own code never makes, and no \
             box of the patch is of one of the {} classes that make it ({}{}), so the C external would read a missing \
             table; it is not lowered in libpd / pdlang mode",
            self.name,
            n.function,
            n.makers.len(),
            shown.join(", "),
            if n.makers.len() > 3 { ", ..." } else { "" }
        ))
    }

    /// The proxy inlet `inlet` of a box with the creation atoms `args` is, if it is one ([`ExtClass::box_lets`]).
    pub fn proxy(&self, inlet: InletIdx, args: &[Arg]) -> Option<&ProxyInlet> {
        self.box_lets(args)
            .proxies
            .iter()
            .find(|p| p.inlet == inlet)
    }

    /// The inlet records the constructor makes for a box with the creation atoms `args` (`inlet_new` and its kin, a
    /// table entry of the runtime each): every inlet past the first, and the first too when it is a proxy inlet (a
    /// `CLASS_NOINLET` class, `lace`, whose inlets are all `inlet_new`'s).
    pub fn inlet_records(&self, args: &[Arg]) -> usize {
        self.box_lets(args).inlets.len().saturating_sub(1)
            + usize::from(self.proxy(InletIdx::new(0), args).is_some())
    }

    /// The proxy classes the class's setup makes (one `class_new` each), by name.
    pub fn proxy_classes(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for p in &self.proxies {
            if !v.contains(&p.class.as_str()) {
                v.push(p.class.as_str());
            }
        }
        v
    }

    /// Does a box with the creation atoms `args` send as many atoms as the list it got, and the descriptor state only
    /// the one-atom case? That is a class with a `list` method and a box with an outlet `c:list1` (`scale`:
    /// `outlet_list(.., ac, ..)` of the scaled copy of the list): a float, a bang and a list of one float are lowered, a
    /// list of two or more floats is not, since the outlet would send a list of that many.
    pub fn sends_the_list_it_got(&self, args: &[Arg]) -> bool {
        self.methods.iter().any(|m| m == "list")
            && self
                .box_lets(args)
                .outlets
                .iter()
                .any(|o| o.list_len() == Some(1))
    }

    /// The `listsends` rule of the method `selector` (`float` or `list`) for a box with the creation atoms `args`:
    /// `None` when the line has no entry for it, or when the box does not send the list it got
    /// ([`ExtClass::sends_the_list_it_got`]: the line is for such boxes only). The `anything` slot of a class whose
    /// `symatoms` line admits it beside a `list` rule that names its atoms ([`ListKind::names_atoms`]) has that rule,
    /// the selector its atom 0 (`unmerge`'s `foo 1 2` is its list `foo 1 2`): the generator admits the slot only so.
    pub fn list_sends(&self, args: &[Arg], selector: &str) -> Option<&ListRule> {
        if !self.sends_the_list_it_got(args) {
            return None;
        }
        let of = |s: &str| self.listsends.iter().find(|r| r.selector == s);
        if selector == "anything" && self.symatoms.iter().any(|(s, _)| s == "anything") {
            return of("list").filter(|r| r.kind.names_atoms());
        }
        of(selector)
    }

    /// The most messages one call of any method sends into a box with the creation atoms `args`, the bound a lowering
    /// of a control class reads: for each method the counts of its outlets added, the largest of those, a proxy inlet's
    /// methods included, from the box's `sends` ([`ExtClass::box_lets`]: a `letshapes` row's at a value of the row).
    /// `None` when a count is unbounded, and also when the descriptor has no `sends` line: a caller that reads `None`
    /// must refuse the class either way.
    pub fn messages_per_call(&self, args: &[Arg]) -> Option<u32> {
        let lets = self.box_lets(args);
        let mut most = 0u32;
        for m in lets.sends? {
            most = most.max(m.total()?);
        }
        for p in lets.proxies {
            for m in p.sends.as_ref()? {
                most = most.max(m.total()?);
            }
        }
        Some(most)
    }

    /// The scalar signal inlet `inlet` holds for these creation atoms (the box's inlet scalars, [`ExtClass::box_lets`]),
    /// or `None` when the constructor gives that inlet none (it reads 0) or when only the constructor knows it
    /// ([`ExtClass::ctor_scalar`]). A symbol where the record wants a number gives the default: the box is refused
    /// elsewhere.
    pub fn inlet_scalar(&self, inlet: InletIdx, args: &[Arg]) -> Option<f64> {
        let s = self
            .box_lets(args)
            .inlet_scalars
            .iter()
            .find(|s| s.inlet == inlet && !s.ctor)?;
        let given = if s.last {
            args.last()
        } else {
            s.arg.and_then(|j| args.get(j))
        };
        Some(match given {
            Some(Arg::Num(v)) => match s.min {
                Some(m) if *v < m => m,
                _ => *v,
            },
            _ => s.default,
        })
    }

    /// Is the scalar of signal inlet `inlet` the constructor's own (`<inlet>=ctor`), a value the compiler cannot compute,
    /// so that the runtime supplies it to the inlet when nothing reaches it? Read from the inlet scalars of a box with
    /// the creation atoms `args` ([`ExtClass::box_lets`]: `xfade~ 2`'s mix inlet is inlet 4, a row's).
    pub fn ctor_scalar(&self, inlet: InletIdx, args: &[Arg]) -> bool {
        self.box_lets(args)
            .inlet_scalars
            .iter()
            .any(|s| s.inlet == inlet && s.ctor)
    }

    /// The let kinds the runtime's `pdlang_ext_new` compares an instance against: one letter per let, `s` a signal
    /// let and `c` a control let, the main inlet first.
    pub fn let_kinds(lets: &[Let]) -> String {
        lets.iter()
            .map(|l| if *l == Let::Signal { 's' } else { 'c' })
            .collect()
    }

    /// How many of `lets` are signal lets.
    pub fn signal_lets(lets: &[Let]) -> usize {
        lets.iter().filter(|l| **l == Let::Signal).count()
    }

    /// The heap, in bytes, the constructor and `dsp` allocate for these creation atoms at the rate the descriptor was
    /// measured at ([`MsgHeap::SR`]): [`ExtClass::ctor_heap`] there. An error when the atoms are not ones the heap rules
    /// cover.
    pub fn heap_ctor_bytes(&self, args: &[Arg]) -> Result<u32, Diag> {
        Ok(self.ctor_heap(args, MsgHeap::SR)? as u32)
    }

    /// The heap, in bytes, the constructor and `dsp` allocate for these creation atoms at the sample rate `max_sr`: the
    /// larger of `heap_ctor` (plus `ceil(heap_sr * (max_sr - 48000) / 48000)` above 48 kHz: an upper bound below it,
    /// where the rule is the 48 kHz heap), each `heap` entry of the `flags` line over the float after its flag, and, for atoms
    /// holding the flags of two `heap` entries, their `pair` entry over the two floats (a flag given more than once read
    /// at its largest float), and each entry of the `heap_args` line over the largest float atom from its position on
    /// ([`ArgHeap`]); a class with a `heap_pow2` line takes that line's sum in place of `heap_ctor` ([`HeapPow2`]), and
    /// a box at a value of a `letshapes` row, or of a class whose creation rule gives the heap (`bonk~`), that heap
    /// ([`ExtClass::box_lets`]); and to all that what the terms of the `heap_shape` line add ([`ShapeTerm`]: `fiddle~`'s peaks buffer, `sigmund~`'s
    /// outlet array). An
    /// error when the atoms hold a flag of a `hangs` entry, when `heap_ctor` or the `heap_pow2` line cannot be
    /// evaluated for the atoms or the line's sum passes its `upto`, when a flag of a `heap` entry has no
    /// float after it (the generator measured `<flag> <float>` only), when the atoms hold the flags of two `heap` entries
    /// and no `pair` entry measured them together, or of three, when such a float atom passes its `heap_args` entry's
    /// `upto`, or when a size (the `heap_shape` terms' included) passes 32 bits.
    pub fn ctor_heap(&self, args: &[Arg], max_sr: u32) -> Result<u64, Diag> {
        // the FFT tables are the ctx's, apart from the instance's heap; a box whose analysis size the compiler cannot
        // bound is refused with the heap's rules
        self.fft_points(args)?;
        if let Some((i, f)) = args.iter().enumerate().find_map(|(i, a)| {
            let Arg::Sym(s) = a else { return None };
            self.flags
                .iter()
                .find(|f| f.flag == *s && f.rule == FlagRule::Hangs)
                .map(|f| (i, f))
        }) {
            return Err(diag!(
                "`{}` has the flag `{}` at creation argument {}: with it the constructor of `{}` never returns (its \
                 descriptor's `flags` line), so it is not lowered in libpd / pdlang mode",
                self.call(args),
                f.flag,
                i,
                self.name
            )
            .code(Code::ClassNotLowered));
        }
        let mut given: Vec<(&str, f64)> = Vec::new();
        for f in self.flags.iter().filter(|f| f.rule.sizes_heap()) {
            let mut largest: Option<f64> = None;
            for (i, _) in args
                .iter()
                .enumerate()
                .filter(|(_, a)| matches!(a, Arg::Sym(s) if *s == f.flag))
            {
                let Some(Arg::Num(v)) = args.get(i + 1) else {
                    return Err(diag!(
                        "`{}` has the flag `{}` with no float after it at creation argument {}: the heap of `{}` was \
                         measured with `{} <float>` only (its descriptor's `flags` line), so it is not lowered in libpd / \
                         pdlang mode",
                        self.call(args),
                        f.flag,
                        i,
                        self.name,
                        f.flag
                    ));
                };
                largest = Some(largest.map_or(*v, |l| l.max(*v)));
            }
            if let Some(v) = largest {
                given.push((f.flag.as_str(), v));
            }
        }
        let pair = match given.as_slice() {
            [] | [_] => None,
            [(a, x), (b, y)] => {
                let Some(p) = self.flag_pairs.iter().find(|p| {
                    p.flags == [a.to_string(), b.to_string()] || p.flags == [b.to_string(), a.to_string()]
                }) else {
                    return Err(diag!(
                        "`{}` has the flags `{}` and `{}`, which each size the heap of `{}`, and its descriptor's \
                         `flags` line measured them one at a time, so it is not lowered in libpd / pdlang mode",
                        self.call(args),
                        a,
                        b,
                        self.name
                    ));
                };
                let (x, y) = if p.flags[0] == *a { (*x, *y) } else { (*y, *x) };
                Some(p.eval(x, y).map_err(|e| {
                    diag!(
                        "`{}`: the heap rule of the flags `{}` and `{}` (its descriptor's `flags` line) cannot be \
                         evaluated for `{}`: {}",
                        self.name,
                        p.flags[0],
                        p.flags[1],
                        self.call(args),
                        e
                    )
                })?)
            }
            [(a, _), (b, _), (c, _), ..] => {
                return Err(diag!(
                    "`{}` has the flags `{}`, `{}` and `{}`, which each size the heap of `{}`, and its descriptor's \
                     `flags` line measured at most two together, so it is not lowered in libpd / pdlang mode",
                    self.call(args),
                    a,
                    b,
                    c,
                    self.name
                ))
            }
        };
        // a box at a value of a `letshapes` row has the row's measured heap in place of `heap_ctor`, and one of a class
        // whose creation rule gives a heap that heap
        let ctor = match (&self.heap_pow2, self.box_lets(args).heap) {
            (_, Some(h)) => h,
            (Some(h), None) => h.eval(self, args)?,
            (None, None) => u64::from(self.heap_ctor.eval(args).map_err(|e| {
                super::coded_as(
                    diag!(
                        "`{}`: the heap rule `heap_ctor` cannot be evaluated for `{}`: {}",
                        self.name,
                        self.call(args),
                        e
                    ),
                    &e,
                )
            })?),
        };
        let mut most = ctor
            + (u64::from(self.heap_sr) * u64::from(max_sr.saturating_sub(MsgHeap::SR)))
                .div_ceil(u64::from(MsgHeap::SR));
        if most > u64::from(u32::MAX) {
            return Err(diag!(
                "`{}`: the heap rule `heap_ctor` with `heap_sr` gives {} bytes for `{}` at {} Hz, outside 0..={}",
                self.name,
                most,
                self.call(args),
                max_sr,
                u32::MAX
            ));
        }
        for (flag, v) in &given {
            let rule = self
                .flags
                .iter()
                .find(|f| f.flag == *flag)
                .map(|f| f.rule.clone());
            if let Some(FlagRule::HeapLog2 {
                mul,
                log2_mul,
                add,
                within,
            }) = rule
            {
                let bytes = heap_log2_bytes(mul, log2_mul, add, within, *v).map_err(|e| {
                    diag!(
                        "`{}`: the heap rule of the flag `{}` (its descriptor's `flags` line) cannot be evaluated for \
                         `{}`: {}, so it is not lowered in libpd / pdlang mode",
                        self.name,
                        flag,
                        self.call(args),
                        e
                    )
                    .code(Code::ClassNotLowered)
                })?;
                most = most.max(bytes);
                continue;
            }
            let Some(FlagRule::Heap {
                rule,
                per_sample_rate,
            }) = rule
            else {
                continue;
            };
            let m = MsgHeap {
                selector: flag.to_string(),
                rule,
                kind: MsgHeapKind::Peak,
                per_sample_rate,
            };
            let bytes = m.eval(&[*v as f32], max_sr).map_err(|e| {
                diag!(
                    "`{}`: the heap rule of the flag `{}` (its descriptor's `flags` line) cannot be evaluated for \
                     `{}`: {}",
                    self.name,
                    flag,
                    self.call(args),
                    e
                )
            })?;
            most = most.max(bytes.unwrap_or(0));
        }
        for h in &self.heap_args {
            let largest = args
                .iter()
                .enumerate()
                .skip(h.arg)
                .filter_map(|(i, a)| match a {
                    Arg::Num(x) if x.is_finite() && *x >= 0.0 => Some((i, *x)),
                    _ => None,
                })
                .fold(None, |m: Option<(usize, f64)>, (i, x)| match m {
                    Some((_, y)) if y >= x => m,
                    _ => Some((i, x)),
                });
            let Some((at, x)) = largest else {
                continue;
            };
            if let Some(upto) = h.upto {
                if x > f64::from(upto) {
                    return Err(diag!(
                        "`{}`: creation argument {} ({}) sizes the heap of `{}`, which its descriptor's `heap_args` \
                         line measured from 0 to {} at creation argument {} on, so it is not lowered in libpd / pdlang \
                         mode",
                        self.call(args),
                        at,
                        x,
                        self.name,
                        upto,
                        h.arg
                    ));
                }
            }
            let mut atoms = vec![0f32; h.arg + 1];
            atoms[h.arg] = x as f32;
            let m = MsgHeap {
                selector: format!("arg{}", h.arg),
                rule: h.rule,
                kind: MsgHeapKind::Peak,
                per_sample_rate: h.per_sample_rate,
            };
            let bytes = m.eval(&atoms, max_sr).map_err(|e| {
                diag!(
                    "`{}`: the heap rule of creation argument {} (its descriptor's `heap_args` line) cannot be \
                     evaluated for `{}`: {}",
                    self.name,
                    h.arg,
                    self.call(args),
                    e
                )
            })?;
            most = most.max(bytes.unwrap_or(0));
        }
        let shape: i128 = self.heap_shape.iter().map(|t| t.bytes(self, args)).sum();
        let total = i128::from(most.max(pair.unwrap_or(0))) + shape;
        if total > i128::from(u32::MAX) {
            return Err(diag!(
                "`{}`: the heap rules with its descriptor's `heap_shape` line give {} bytes for `{}`, outside 0..={}",
                self.name,
                total,
                self.call(args),
                u32::MAX
            ));
        }
        Ok(total as u64)
    }

    /// Check the creation atoms the way Pd's `pd_typedmess` marshals them for the object maker
    /// (`src/m_class.c` at f009fd8d): each argument must be of the type `class_new` listed, a required one must be
    /// present, and a float given where a symbol is wanted fails unless it is 0 (an unfilled `$` argument). A box that
    /// fails posts `bad arguments for message '<class>' to object 'objectmaker'` and is not created. Arguments past
    /// the last type are never looked at, so they are accepted: the result is how many Pd ignores. An `A_GIMME`
    /// constructor is handed every atom unchecked (Pd drops none, whatever the constructor does with them), so the
    /// result is 0.
    pub fn check_creation(&self, args: &[Arg]) -> Result<usize, Diag> {
        if self.creation == [CreationType::Gimme] {
            return Ok(0);
        }
        let bad = |why: String| {
            Err(diag!(
                "bad arguments for object `{}`: {}; the creation types are ({})",
                self.call(args),
                why,
                self.types_text()
            )
            .code(Code::BadArgument))
        };
        for (i, t) in self.creation.iter().enumerate() {
            match args.get(i) {
                None if t.is_required() => {
                    return bad(format!(
                        "argument {} is missing, {} is required",
                        i,
                        t.name()
                    ))
                }
                None => {}
                Some(Arg::Num(_)) if t.is_float() => {}
                Some(Arg::Num(n)) if *n == 0.0 => {}
                Some(Arg::Num(n)) => {
                    return bad(format!(
                        "argument {} (`{}`) is a float, {} takes a symbol",
                        i,
                        n,
                        t.name()
                    ))
                }
                Some(Arg::Sym(_)) if !t.is_float() => {}
                Some(Arg::Sym(s)) => {
                    return bad(format!(
                        "argument {} (`{}`) is a symbol, {} takes a float",
                        i,
                        s,
                        t.name()
                    ))
                }
            }
        }
        Ok(args.len().saturating_sub(self.creation.len()))
    }

    /// The `variadic table` row of an instance with these creation atoms: the row of as many of the atoms its constructor
    /// is handed ([`handed`]), each of the kind the instance's is. `None` for a class with no table, or when no row has
    /// them.
    pub fn table_row(&self, args: &[Arg]) -> Option<&ShapeRow> {
        let given = handed(&self.creation, args);
        self.table.iter().find(|r| {
            let atoms = handed(&self.creation, &r.args);
            atoms.len() == given.len() && atoms.iter().zip(given).all(|(a, g)| a.takes(g))
        })
    }

    /// Check that an instance with these creation atoms has lets the descriptor gives with all the lowering reads of
    /// them: always for a class of `variadic none`; for a `variadic table` class, when a row matches the atoms
    /// ([`ExtClass::table_row`]) and its lets are those of the `inlets` / `outlets` lines or it has parts of its own
    /// ([`ShapeRow::lets`]: `routeall a b`). An instance no row covers is refused (the constructor may make other lets for
    /// it), and so is one whose row has other lets and no parts (`pak 1 2 3` has three inlets and sends lists of
    /// three). Then, for a class with a `letvalues` line, an instance whose creation atom of an
    /// entry is a float in none of the entry's ranges is checked against the `letshapes` line: a value in a row builds
    /// with the row's lets ([`ExtClass::box_lets`]: `router 5`, `xfade~ 2.5`), and one in no row is refused
    /// (`xfade~ 9`, `router 9`); a value in a range builds with the lines' lets (`xfade~ 0`, `xfade~ 1.5`: Pd truncates
    /// and clips them to one channel). A class whose `letvalues` line has two entries has no row, so each such value is
    /// refused. A value is compared as Pd's box holds it, rounded to a 32-bit float. The ranges were measured with
    /// float atoms before the entry's, so an instance with a symbol there or before it (`autofade~ lin 10 2`, whose
    /// atom 1 is a fade time) is left to [`ExtClass::symbol_args_refusal`].
    pub fn check_shape(&self, args: &[Arg]) -> Result<(), Diag> {
        self.check_table(args)?;
        let Some((lv, x)) = self.letvalues.iter().find_map(|lv| match args.get(lv.arg) {
            Some(Arg::Num(x))
                if !lv.ranges.iter().any(|r| r.contains(*x as f32 as f64))
                    && args[..lv.arg].iter().all(|a| matches!(a, Arg::Num(_))) =>
            {
                Some((lv, *x))
            }
            _ => None,
        }) else {
            return Ok(());
        };
        if self.box_lets(args).heap.is_some() {
            return Ok(());
        }
        Err(diag!(
            "`{}` has creation argument {} of {}: the constructor of `{}` makes other lets for it than its `inlets` / \
             `outlets` lines (`{}`), and its descriptor's `letvalues` line (`{}`) lists only values {} there, so it is \
             not lowered in libpd / pdlang mode",
            self.call(args),
            lv.arg,
            x,
            self.name,
            lets_text(&self.inlets, &self.outlets),
            letvalues_text(&self.letvalues),
            ranges_words(&lv.ranges)
        ))
    }

    /// The outlets of a box of the class created with the atoms `args`, the ones its constructor makes: by the class's
    /// rule over its creation atoms ([`CREATION_RULES`]: `fiddle~ 1024 2` has two pitch outlets, `bonk~ -nsigs 2` two
    /// raw lists; the line's for atoms the rule refuses, which are never built), or by its creation
    /// words, one outlet per word of the `words` line in the atoms' order (`sigmund~ pitch env note`: three float
    /// outlets), when every such word gives its outlets ([`WordLets::Lets`]). Any other class, and a box with no such
    /// word, has the `outlets` line's. A box whose words are refused ([`ExtClass::words_refusal`]) is never built, and
    /// gets the line's. Each rule chooses only control outlets, so a box's signal outlets are the class's. A class with
    /// neither has its box's outlets ([`ExtClass::box_lets`]): a `letshapes` row's at a value of the row.
    pub fn box_outlets(&self, args: &[Arg]) -> std::borrow::Cow<'_, [Let]> {
        if let Some(shape) = self.creation_shape(args) {
            let lets = shape
                .outlets
                .iter()
                .map(|t| parse_let(t, true, false).expect("a creation rule writes valid lets"))
                .collect();
            return std::borrow::Cow::Owned(lets);
        }
        match self.words_outlets(args) {
            Some(lets) => std::borrow::Cow::Owned(lets),
            None => std::borrow::Cow::Borrowed(self.box_lets(args).outlets),
        }
    }

    /// The lets of a box of the class created with the atoms `args`, with its inlet scalars, proxies, sends and heap:
    /// the `letshapes` row's when the atom of the class's `letvalues` entry is a float in the row's range (compared as
    /// Pd's box holds it, rounded to a 32-bit float) and every atom before it a float, the `variadic table` row's when
    /// the row the atoms match has parts of its own ([`ShapeRow::lets`]), else the class's own lines (`heap` then
    /// `None`), with the signal inlets and the heap of the class's creation rule where it gives them
    /// ([`CREATION_RULES`], whose outlets [`ExtClass::box_outlets`] gives). [`ExtClass::check_shape`] builds a value of
    /// a row.
    pub fn box_lets(&self, args: &[Arg]) -> BoxLets<'_> {
        let row = match self.letvalues.as_slice() {
            [lv] if !self.letshapes.is_empty() => match args.get(lv.arg) {
                Some(Arg::Num(x)) if args[..lv.arg].iter().all(|a| matches!(a, Arg::Num(_))) => {
                    let x = *x as f32 as f64;
                    self.letshapes.iter().find(|s| s.range.contains(x))
                }
                _ => None,
            },
            _ => None,
        };
        if let Some(l) = self.table_row(args).and_then(|r| r.lets.as_ref()) {
            return BoxLets {
                inlets: &l.inlets,
                outlets: &l.outlets,
                inlet_scalars: &l.inlet_scalars,
                proxies: &l.proxies,
                sends: l.sends.as_deref(),
                outshapes: &l.outshapes,
                heap: Some(u64::from(l.heap)),
            };
        }
        match row {
            Some(s) => BoxLets {
                inlets: &s.inlets,
                outlets: &s.outlets,
                inlet_scalars: &s.inlet_scalars,
                proxies: &s.proxies,
                sends: s.sends.as_deref(),
                outshapes: &s.outshapes,
                heap: Some(u64::from(s.heap)),
            },
            None => {
                let shape = self.creation_shape(args);
                BoxLets {
                    inlets: match shape.as_ref().and_then(|s| s.signal_inlets) {
                        Some(n) => &SIGNAL_INLETS[..n],
                        None => &self.inlets,
                    },
                    outlets: &self.outlets,
                    inlet_scalars: &self.inlet_scalars,
                    proxies: &self.proxies,
                    sends: self.sends.as_deref(),
                    outshapes: &self.outshapes,
                    heap: shape.and_then(|s| s.heap),
                }
            }
        }
    }

    /// The shape the class's creation rule gives a box with the atoms `args`; `None` for a class with no rule and for
    /// atoms the rule refuses ([`ExtClass::creation_shape_refusal`]).
    fn creation_shape(&self, args: &[Arg]) -> Option<CreationShape> {
        (self.creation_rule()?.shape)(args).ok()
    }

    /// The class's entry of [`CREATION_RULES`], if it has one.
    fn creation_rule(&self) -> Option<&'static CreationRule> {
        CREATION_RULES
            .iter()
            .find(|r| self.library_name() == r.library && self.setup == r.setup)
    }

    /// The outlets the creation words of `args` give ([`ExtClass::box_outlets`]), each word's in order; `None` when the
    /// atoms hold no word of the `words` line, or one that is refused or whose outlets the line does not give.
    fn words_outlets(&self, args: &[Arg]) -> Option<Vec<Let>> {
        let mut outs: Vec<Let> = Vec::new();
        for a in args {
            let Arg::Sym(s) = a else { continue };
            match self.words.iter().find(|(w, _)| w == s) {
                Some((_, WordLets::Lets(l))) => outs.extend(l.iter().cloned()),
                Some(_) => return None,
                None => {}
            }
        }
        (!outs.is_empty()).then_some(outs)
    }

    /// The `variadic table` half of [`ExtClass::check_shape`].
    fn check_table(&self, args: &[Arg]) -> Result<(), Diag> {
        if self.table.is_empty() {
            return Ok(());
        }
        let n = handed(&self.creation, args).len();
        let Some(row) = self.table_row(args) else {
            let mut counts: Vec<usize> = self
                .table
                .iter()
                .map(|r| handed(&self.creation, &r.args).len())
                .collect();
            counts.sort_unstable();
            counts.dedup();
            let counts: Vec<String> = counts.iter().map(|c| c.to_string()).collect();
            return Err(diag!(
                "creation arguments ({}) are not covered by the descriptor of `{}`: its `variadic` table has rows of {} \
                 argument(s){}, and an instance no row matches is not lowered in libpd / pdlang mode",
                n,
                self.name,
                counts.join(", "),
                if args.iter().any(|a| matches!(a, Arg::Sym(_))) {
                    " (a row matches the floats and symbols, position by position)"
                } else {
                    ""
                }
            ).code(Code::BadArgument));
        };
        if row.lets.is_some() || row.inlets == self.inlets && row.outlets == self.outlets {
            return Ok(());
        }
        Err(diag!(
            "creation arguments ({}) give `{}` the lets `{}` (a row of its descriptor's `variadic` table): a C external \
             with lets other than its `inlets` / `outlets` lines (`{}`) is not lowered in libpd / pdlang mode",
            n,
            self.call(args),
            lets_text(&row.inlets, &row.outlets),
            lets_text(&self.inlets, &self.outlets)
        ).code(Code::BadArgument))
    }

    /// The refusal of an instance whose creation atoms make Pd's output multichannel (the `multiout` line's `args=<n>`:
    /// more than `n` floats; `arg<i>=<n>`: creation atom `i` a float above `n`), `signal_into(k)` telling whether a
    /// signal reaches its inlet `k`. Every float atom counts, so a flag's value counts too (`ffdelay~ -size 100 10` is
    /// refused, though Pd's is one channel), and a value is compared before Pd truncates it (`repeat~ 1.5` is refused,
    /// though Pd's is one channel).
    pub fn multiout_args_refusal(
        &self,
        args: &[Arg],
        signal_into: &dyn Fn(usize) -> bool,
    ) -> Option<String> {
        let mo = self.multiout.as_ref()?;
        let floats = args.iter().filter(|a| matches!(a, Arg::Num(_))).count();
        if let Some(most) = mo
            .args
            .filter(|&most| floats > most && !mo.unconnected.is_some_and(signal_into))
        {
            return Some(format!(
                "`{}` has {} float creation arguments: Pd's `dsp` makes the output of `{}` multichannel for more than \
                 {}{} (its descriptor's `multiout` line), and pdlang's signals have one channel, so it is not lowered in \
                 libpd / pdlang mode",
                self.call(args),
                floats,
                self.name,
                most,
                multiout_cond(mo.unconnected)
            ));
        }
        if !mo.unconnected.is_some_and(signal_into) {
            for (flag, most) in &mo.flag_atoms {
                let Some(i) = args
                    .iter()
                    .position(|a| matches!(a, Arg::Sym(s) if s == flag))
                else {
                    continue;
                };
                let k = args[i + 1..]
                    .iter()
                    .take_while(|a| matches!(a, Arg::Num(_)))
                    .count();
                if k > *most {
                    return Some(format!(
                        "`{}` has the flag `{}` with {} floats after it at creation argument {}: Pd's `dsp` makes the \
                         output of `{}` multichannel for more than {}{} (its descriptor's `multiout` line, its `f:{}` \
                         entry), and pdlang's signals have one channel, so it is not lowered in libpd / pdlang mode",
                        self.call(args),
                        flag,
                        k,
                        i,
                        self.name,
                        most,
                        multiout_cond(mo.unconnected),
                        flag
                    ));
                }
            }
        }
        if mo.vunconnected.is_some_and(signal_into) {
            return None;
        }
        if let Some(why) = self.multiout_flag_refusal(mo, args) {
            return Some(why);
        }
        let (i, x, most) = mo
            .arg_values
            .iter()
            .find_map(|&(i, most)| match args.get(i) {
                Some(Arg::Num(x)) if *x > most as f64 => Some((i, *x, most)),
                _ => None,
            })?;
        Some(format!(
            "`{}` has creation argument {} of {}: Pd's `dsp` makes the output of `{}` multichannel for a value above \
             {}{} (its descriptor's `multiout` line), and pdlang's signals have one channel, so it is not lowered in \
             libpd / pdlang mode",
            self.call(args),
            i,
            x,
            self.name,
            most,
            multiout_cond(mo.vunconnected)
        ))
    }

    /// The refusal of creation atoms holding the flag `-<sel>` of a `v:<sel>=<n>` entry of the `multiout` line followed
    /// by a float above `n`, or by no float: the flag sets what the method does (`white~ -ch 2` is `white~`'s `ch 2`,
    /// `xselect.mc~ -n 2` its `n 2`), so Pd's output is multichannel for the value the method's entry refuses, and a
    /// flag without a float is a form the generator did not measure.
    fn multiout_flag_refusal(&self, mo: &MultiOut, args: &[Arg]) -> Option<String> {
        let (i, sel, most) = args.iter().enumerate().find_map(|(i, a)| {
            let Arg::Sym(s) = a else { return None };
            let sel = s.strip_prefix('-')?;
            let &(_, most) = mo.values.iter().find(|(v, _)| v == sel)?;
            match args.get(i + 1) {
                Some(Arg::Num(x)) if *x <= most as f64 => None,
                _ => Some((i, sel, most)),
            }
        })?;
        let value = match args.get(i + 1) {
            Some(Arg::Num(x)) => format!("{}", x),
            _ => "no float".to_string(),
        };
        Some(format!(
            "`{}` has the flag `-{}` with {} after it at creation argument {}: it sets what a `{}` message does, and \
             Pd's `dsp` makes the output of `{}` multichannel after one whose first atom is above {}{} (its \
             descriptor's `multiout` line, its `v:{}` entry), and pdlang's signals have one channel, so it is not \
             lowered in libpd / pdlang mode",
            self.call(args),
            sel,
            value,
            i,
            sel,
            self.name,
            most,
            multiout_cond(mo.vunconnected),
            sel
        ))
    }

    /// The refusal of creation atoms that turn on a heap leak: a flag of the `leaks` line ([`Leak`]) with anything but
    /// the float 0 after it (`envgen~ -suspoint 2`), wherever it is. `None` with no such flag, or with each one followed
    /// by 0, which leaves the leak off as the generator measured.
    pub fn leak_flag_refusal(&self, args: &[Arg]) -> Option<String> {
        let (i, l) = args.iter().enumerate().find_map(|(i, a)| {
            let Arg::Sym(s) = a else { return None };
            let l = self.leaks.iter().find(|l| l.is_flag() && l.trigger == *s)?;
            (!matches!(args.get(i + 1), Some(Arg::Num(x)) if *x == 0.0)).then_some((i, l))
        })?;
        let value = match args.get(i + 1) {
            Some(Arg::Num(x)) => format!("{} after it", x),
            Some(Arg::Sym(s)) => format!("`{}` after it", s),
            None => "nothing after it".to_string(),
        };
        Some(format!(
            "`{}` has the flag `{}` with {} at creation argument {}: a value other than 0 turns on a heap leak of \
             `{}`, where each `{}` keeps {}",
            self.call(args),
            l.trigger,
            value,
            i,
            self.name,
            l.call,
            LEAK_REFUSAL
        ))
    }

    /// The refusal of a message into a box of the class that calls the method `selector` when it is a trigger of the
    /// `leaks` line ([`Leak`]): whatever its value (a `suspoint 0` too, as a later message may carry another).
    pub fn leak_msg_refusal(&self, selector: &str) -> Option<String> {
        let l = self
            .leaks
            .iter()
            .find(|l| !l.is_flag() && l.trigger == selector)?;
        Some(format!(
            "a `{}` message into `{}` turns on a heap leak, where each `{}` keeps {}",
            l.trigger, self.name, l.call, LEAK_REFUSAL
        ))
    }

    /// The refusal of creation atoms holding a symbol at or before an atom a positional rule of the descriptor reads as
    /// a float: an `inlet_scalars` entry `<inlet>=arg<j>` (any symbol for `arglast`), a `letvalues` entry and a
    /// `multiout` `arg<i>` entry. The generator measured each rule with float atoms, and a flag before the atom moves
    /// the value the constructor reads (`autofade~ lin 10 2`). First, the refusal of creation words
    /// ([`ExtClass::words_refusal`]) and of atoms the class's creation rule gives no shape
    /// ([`ExtClass::creation_shape_refusal`]), then of a flag the `flags` line holds as `refused`, wherever it is.
    pub fn symbol_args_refusal(&self, args: &[Arg]) -> Option<String> {
        if let Some(why) = self.words_refusal(args) {
            return Some(why);
        }
        if let Some(why) = self.creation_shape_refusal(args) {
            return Some(why);
        }
        if let Some((i, f)) = args.iter().enumerate().find_map(|(i, a)| {
            let Arg::Sym(s) = a else { return None };
            self.flags
                .iter()
                .find(|f| f.flag == *s && f.rule == FlagRule::Refused)
                .map(|f| (i, f))
        }) {
            return Some(format!(
                "`{}` has the flag `{}` at creation argument {}: with it the constructor of `{}` makes other lets, or its \
                 outlets send other messages, than its descriptor's `inlets` / `outlets` lines hold (its `flags` line), \
                 so it is not lowered in libpd / pdlang mode",
                self.call(args),
                f.flag,
                i,
                self.name
            ));
        }
        let sym_upto = |j: usize| {
            args.iter()
                .take(j.saturating_add(1))
                .position(|a| matches!(a, Arg::Sym(_)))
        };
        let mut rules: Vec<(usize, String)> = Vec::new();
        for s in self.box_lets(args).inlet_scalars.iter().filter(|s| !s.ctor) {
            if s.last {
                rules.push((
                    usize::MAX,
                    format!("`inlet_scalars` entry of inlet {} (`arglast`)", s.inlet),
                ));
            } else if let Some(j) = s.arg {
                rules.push((
                    j,
                    format!("`inlet_scalars` entry of inlet {} (`arg{}`)", s.inlet, j),
                ));
            }
        }
        for lv in &self.letvalues {
            rules.push((lv.arg, format!("`letvalues` entry `arg{}`", lv.arg)));
        }
        if let Some(mo) = &self.multiout {
            for &(i, _) in &mo.arg_values {
                rules.push((i, format!("`multiout` entry `arg{}`", i)));
            }
        }
        let (k, rule) = rules
            .into_iter()
            .find_map(|(j, rule)| sym_upto(j).map(|k| (k, rule)))?;
        let Some(Arg::Sym(s)) = args.get(k) else {
            return None;
        };
        Some(format!(
            "`{}` has the symbol `{}` at creation argument {}: its descriptor's {} reads a creation argument at or \
             after it as a float, measured with float arguments only, so it is not lowered in libpd / pdlang mode",
            self.call(args),
            s,
            k,
            rule
        ))
    }

    /// The refusal of a `sel` message of the atoms `atoms` into an instance with these creation atoms when it makes Pd's
    /// output multichannel (the `multiout` line's `m:<sel>=<n>`: more than `n` atoms; `v:<sel>=<n>`: a first atom above
    /// `n`, or one whose value only the running patch knows), `signal_into` as in [`ExtClass::multiout_args_refusal`].
    /// First, the refusal of a method no message may call ([`ExtClass::message_refusal`]).
    pub fn multiout_msg_refusal(
        &self,
        sel: &str,
        atoms: &[AtomValue],
        args: &[Arg],
        signal_into: &dyn Fn(usize) -> bool,
    ) -> Option<String> {
        if let Some(why) = self.message_refusal(sel, atoms, args) {
            return Some(why);
        }
        let mo = self.multiout.as_ref()?;
        let tail = |most: usize, cond: Option<usize>| {
            format!(
                "{}{} (its descriptor's `multiout` line), and pdlang's signals have one channel, so it is not lowered \
                 in libpd / pdlang mode",
                most,
                multiout_cond(cond)
            )
        };
        if let Some(&(_, most)) = mo.methods.iter().find(|(s, most)| {
            s == sel && atoms.len() > *most && !mo.unconnected.is_some_and(signal_into)
        }) {
            return Some(format!(
                "a `{}` message of {} atoms into `{}`: Pd's `dsp` makes the output of `{}` multichannel after one of \
                 more than {}",
                sel,
                atoms.len(),
                self.call(args),
                self.name,
                tail(most, mo.unconnected)
            ));
        }
        if mo.vunconnected.is_some_and(signal_into) {
            return None;
        }
        let most = mo.values.iter().find(|(s, _)| s == sel)?.1;
        let first = match atoms.first()? {
            Some(x) if f64::from(*x) > most as f64 => format!("of first atom {}", x),
            Some(_) => return None,
            None => "whose first atom is a run-time value pdlang does not bound".to_string(),
        };
        Some(format!(
            "a `{}` message {} into `{}`: Pd's `dsp` makes the output of `{}` multichannel after one whose first atom \
             is above {}",
            sel,
            first,
            self.call(args),
            self.name,
            tail(most, mo.vunconnected)
        ))
    }

    /// `peakamp~ 10`: the box as a patch writes it, for a message.
    fn call(&self, args: &[Arg]) -> String {
        let mut s = self.name.clone();
        for a in args {
            s.push(' ');
            match a {
                Arg::Num(n) => s.push_str(&n.to_string()),
                Arg::Sym(t) => s.push_str(t),
            }
        }
        s
    }

    fn types_text(&self) -> String {
        if self.creation.is_empty() {
            "none".to_string()
        } else {
            self.creation
                .iter()
                .map(|t| t.name())
                .collect::<Vec<_>>()
                .join(" ")
        }
    }
}

/// Parse the `inlet_scalars` value: entries `<inlet>=arg<i>:<default>`, `<inlet>=arg<i>:<default>:min<m>`,
/// `<inlet>=arglast:<default>[:min<m>]`, `<inlet>=const:<value>` and `<inlet>=ctor` (a value only the constructor
/// knows). Each inlet must be a signal inlet of the class,
/// listed once, and an argument must be a float the constructor's types list (any position for an `A_GIMME`
/// constructor); `arglast` needs an `A_GIMME` constructor or one whose every type is a float. `whose` names the lets'
/// owner in a refusal (`the class`, `the row`).
fn parse_inlet_scalars(
    v: &str,
    inlets: &[Let],
    creation: &[CreationType],
    whose: &str,
) -> Result<Vec<InletScalar>, Diag> {
    let mut out: Vec<InletScalar> = Vec::new();
    for entry in v.split_whitespace() {
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `<inlet>=arg<i>:<default>[:min<m>]`, `<inlet>=arglast:<default>[:min<m>]`, `<inlet>=const:<value>` or `<inlet>=ctor`)",
                entry
            )
        };
        let number = |s: &str| {
            s.parse::<f64>()
                .ok()
                .filter(|x| x.is_finite())
                .ok_or_else(|| format!("`{}` in `{}` is not a finite number", s, entry))
        };
        let (inlet, rest) = entry.split_once('=').ok_or_else(malformed)?;
        let inlet = inlet.parse::<usize>().map_err(|_| malformed())?;
        let parts: Vec<&str> = rest.split(':').collect();
        let ctor = parts == ["ctor"];
        let (arg, last, default, min) = match parts.as_slice() {
            ["ctor"] => (None, false, 0.0, None),
            ["const", value] => (None, false, number(value)?, None),
            [a, default] | [a, default, _] if a.starts_with("arg") => {
                let min = match parts.get(2) {
                    None => None,
                    Some(m) => Some(number(m.strip_prefix("min").ok_or_else(malformed)?)?),
                };
                if *a == "arglast" {
                    (None, true, number(default)?, min)
                } else {
                    let arg = a[3..].parse::<usize>().map_err(|_| malformed())?;
                    (Some(arg), false, number(default)?, min)
                }
            }
            _ => return Err(malformed()),
        };
        if last
            && creation != [CreationType::Gimme]
            && (creation.is_empty() || !creation.iter().all(|t| t.is_float()))
        {
            let types = creation.iter().map(|t| t.name()).collect::<Vec<_>>();
            return Err(diag!(
                "`{}`: the last argument is not always a float (creation types: {})",
                entry,
                if types.is_empty() {
                    "none".to_string()
                } else {
                    types.join(" ")
                }
            ));
        }
        match inlets.get(inlet) {
            None => {
                return Err(diag!(
                    "`{}`: inlet {} is past the {} inlets of {}",
                    entry,
                    inlet,
                    inlets.len(),
                    whose
                ))
            }
            Some(Let::Control(_)) => {
                return Err(diag!("`{}`: inlet {} is not a signal inlet", entry, inlet))
            }
            Some(Let::Signal) => {}
        }
        if out.iter().any(|s| s.inlet == InletIdx::new(inlet)) {
            return Err(diag!("inlet {} is listed twice", inlet));
        }
        if let Some(j) = arg {
            if creation != [CreationType::Gimme] {
                match creation.get(j) {
                    None => {
                        return Err(diag!(
                            "`{}`: argument {} is past the creation types ({} listed)",
                            entry,
                            j,
                            creation.len()
                        ))
                    }
                    Some(t) if !t.is_float() => {
                        return Err(diag!(
                            "`{}`: argument {} is {}, not a float",
                            entry,
                            j,
                            t.name()
                        ))
                    }
                    Some(_) => {}
                }
            }
        }
        out.push(InletScalar {
            inlet: InletIdx::new(inlet),
            arg,
            last,
            default,
            min,
            ctor,
        });
    }
    Ok(out)
}

/// A `methods` word, `<selector>` or `<selector>(<types>)`: its selector unescaped.
fn parse_method(t: &str) -> Result<String, Diag> {
    let sel = t.split('(').next().unwrap_or("");
    let tail = &t[sel.len()..];
    if sel.is_empty() || !(tail.is_empty() || (tail.starts_with('(') && tail.ends_with(')'))) {
        return Err(diag!("malformed method `{}`", t));
    }
    unescape_selector(sel)
}

/// Parse the `proxy_inlets` value: entries `<inlet>=<class>:<method>,<method>...` (no method after the `:` for a proxy
/// class with none), the class name and each method written as in `methods` (a selector escaped). Each inlet must be a
/// `c` inlet of the class (one that forwards every message), listed once; the result is ascending by inlet. `whose` names
/// the lets' owner in a refusal (`the class`, `the row`).
fn parse_proxy_inlets(v: &str, inlets: &[Let], whose: &str) -> Result<Vec<ProxyInlet>, Diag> {
    let mut out: Vec<ProxyInlet> = Vec::new();
    for entry in v.split_whitespace() {
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `<inlet>=<class>:<method>,<method>...`)",
                entry
            )
        };
        let (inlet, rest) = entry.split_once('=').ok_or_else(malformed)?;
        let inlet = inlet.parse::<usize>().map_err(|_| malformed())?;
        let (class, ms) = rest.split_once(':').ok_or_else(malformed)?;
        if class.is_empty() {
            return Err(malformed());
        }
        match inlets.get(inlet) {
            None => {
                return Err(diag!(
                    "`{}`: inlet {} is past the {} inlets of {}",
                    entry,
                    inlet,
                    inlets.len(),
                    whose
                ))
            }
            Some(Let::Control(None)) => {}
            Some(_) => {
                return Err(diag!(
                    "`{}`: inlet {} is not a `c` inlet (one that forwards every message)",
                    entry,
                    inlet
                ))
            }
        }
        if out.iter().any(|p| p.inlet == InletIdx::new(inlet)) {
            return Err(diag!("inlet {} is listed twice", inlet));
        }
        let methods = ms
            .split(',')
            .filter(|m| !m.is_empty())
            .map(parse_method)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| format!("`{}`: {}", entry, e))?;
        out.push(ProxyInlet {
            inlet: InletIdx::new(inlet),
            class: unescape_selector(class).map_err(|e| format!("`{}`: {}", entry, e))?,
            methods,
            sends: None,
        });
    }
    out.sort_by_key(|p| p.inlet);
    Ok(out)
}

/// Parse a whole `sends` value: the class's entries ([`parse_sends`] over `methods` and `outlets`) and the
/// `<inlet>:<selector>=...` entries of the proxy methods (a selector writes `:` escaped), which set each of `proxies`'
/// `sends` (every proxy method listed, as the class's are).
fn parse_sends_line(
    v: &str,
    methods: &[String],
    outlets: &[Let],
    proxies: &mut [ProxyInlet],
    whose: &str,
) -> Result<Vec<MethodSends>, Diag> {
    let (mut own, mut by_inlet): (Vec<&str>, Vec<(InletIdx, Vec<&str>)>) = (Vec::new(), Vec::new());
    for entry in v.split_whitespace().filter(|e| *e != "(none)") {
        let lhs = entry.split('=').next().unwrap_or("");
        match lhs.split_once(':') {
            None => own.push(entry),
            Some((k, sel)) => {
                let k = InletIdx::new(
                    k.parse::<usize>()
                        .map_err(|_| diag!("`{}`: `{}` is not an inlet", entry, k))?,
                );
                if proxies.iter().all(|p| p.inlet != k) {
                    return Err(diag!("`{}`: inlet {} is not a proxy inlet", entry, k));
                }
                let e = &entry[lhs.len() - sel.len()..];
                match by_inlet.iter_mut().find(|(i, _)| *i == k) {
                    Some((_, es)) => es.push(e),
                    None => by_inlet.push((k, vec![e])),
                }
            }
        }
    }
    let joined = |es: &[&str]| {
        if es.is_empty() {
            "(none)".to_string()
        } else {
            es.join(" ")
        }
    };
    for p in proxies.iter_mut() {
        let es = by_inlet
            .iter()
            .find(|(i, _)| *i == p.inlet)
            .map(|(_, es)| es.as_slice())
            .unwrap_or(&[]);
        p.sends = Some(
            parse_sends(&joined(es), &p.methods, outlets, whose)
                .map_err(|e| diag!("inlet {}: {}", p.inlet, e))?,
        );
    }
    parse_sends(&joined(&own), methods, outlets, whose)
}

/// Parse the `close_sends` value: the one entry `loadbang=<outlet>:<count>[,<outlet>:<count>...]` of a `sends` line
/// ([`parse_sends`]), for a class with a `loadbang` method. The writer emits the line only for a call that sends, so
/// `loadbang=none` is refused too.
fn parse_close_sends(v: &str, methods: &[String], outlets: &[Let]) -> Result<MethodSends, Diag> {
    if !methods.iter().any(|m| m == "loadbang") {
        return Err(diag!("the class has no `loadbang` method"));
    }
    let only = ["loadbang".to_string()];
    let mut sent = parse_sends(v, &only, outlets, "the class")?;
    match sent.pop() {
        Some(m) if !m.outlets.is_empty() => Ok(m),
        _ => Err(diag!(
            "`{}`: a `loadbang` call with `LB_CLOSE` that sends nothing has no line",
            v
        )),
    }
}

/// Parse the `sends` value: one entry per method, `<selector>=<outlet>:<count>[,<outlet>:<count>...]` (`<count>` a positive
/// integer or `unbounded`) or `<selector>=none`; `(none)` for a class with no methods. Each selector must be one of
/// `methods`, listed once, and every method must be listed, so that a reader never has to infer what a method sends; each
/// outlet must be a control outlet of the class, listed once for its method. The result is in the order of `methods`.
/// `whose` names the outlets' owner in a refusal (`the class`, `the row`).
fn parse_sends(
    v: &str,
    methods: &[String],
    outlets: &[Let],
    whose: &str,
) -> Result<Vec<MethodSends>, Diag> {
    let mut out: Vec<MethodSends> = Vec::new();
    if v != "(none)" {
        for entry in v.split_whitespace() {
            let malformed = || {
                diag!(
                    "malformed entry `{}` (expected `<selector>=<outlet>:<count>[,<outlet>:<count>...]` or `<selector>=none`)",
                    entry
                )
            };
            let (selector, rest) = entry.split_once('=').ok_or_else(malformed)?;
            if selector.is_empty() {
                return Err(malformed());
            }
            let selector = unescape_selector(selector)?;
            let selector = selector.as_str();
            if !methods.iter().any(|m| m == selector) {
                return Err(diag!(
                    "`{}`: `{}` is not one of the methods of the class",
                    entry,
                    selector
                ));
            }
            if out.iter().any(|m| m.selector == selector) {
                return Err(diag!("method `{}` is listed twice", selector));
            }
            let mut sent: Vec<(OutletIdx, SendCount)> = Vec::new();
            if rest != "none" {
                for part in rest.split(',') {
                    let (outlet, count) = part.split_once(':').ok_or_else(malformed)?;
                    let outlet = OutletIdx::new(outlet.parse::<usize>().map_err(|_| malformed())?);
                    let count = match count {
                        "unbounded" => SendCount::Unbounded,
                        n => match n.parse::<u32>().map_err(|_| malformed())? {
                            0 => {
                                return Err(diag!(
                                    "`{}`: the count of outlet {} is 0 (a method that sends nothing from an outlet has no entry for it)",
                                    entry, outlet
                                ))
                            }
                            n => SendCount::Bounded(n),
                        },
                    };
                    match outlets.get(outlet.index()) {
                        None => {
                            return Err(diag!(
                                "`{}`: outlet {} is past the {} outlets of {}",
                                entry,
                                outlet,
                                outlets.len(),
                                whose
                            ))
                        }
                        Some(Let::Signal) => {
                            return Err(diag!("`{}`: outlet {} is a signal outlet", entry, outlet))
                        }
                        Some(Let::Control(_)) => {}
                    }
                    if sent.iter().any(|(o, _)| *o == outlet) {
                        return Err(diag!(
                            "`{}`: outlet {} is listed twice for `{}`",
                            entry,
                            outlet,
                            selector
                        ));
                    }
                    sent.push((outlet, count));
                }
                sent.sort_by_key(|(o, _)| *o);
            }
            out.push(MethodSends {
                selector: selector.to_string(),
                outlets: sent,
            });
        }
    }
    let mut ordered = Vec::with_capacity(methods.len());
    for m in methods {
        match out.iter().position(|e| e.selector == *m) {
            Some(i) => ordered.push(out.swap_remove(i)),
            None => return Err(diag!("method `{}` has no entry", m)),
        }
    }
    Ok(ordered)
}

/// Parse the `msgheap` value: entries joined by ` ; `, each `<selector> <rule> <kind>` or `<selector> <rule> <kind> sr`,
/// the rule one [`SizeRule::parse`] reads, the kind `peak` or `each` ([`MsgHeapKind`]). Each selector must be one of
/// `methods` and listed once; `sr` ([`MsgHeap::per_sample_rate`]) needs an `arg<i>` rule, the only one with an argument
/// to scale. The result is in the order of `methods`.
fn parse_msgheap(v: &str, methods: &[String]) -> Result<Vec<MsgHeap>, Diag> {
    let mut out: Vec<MsgHeap> = Vec::new();
    for entry in v.split(';').map(str::trim) {
        let t: Vec<&str> = entry.split_whitespace().collect();
        let sr = t.last() == Some(&"sr");
        let n = t.len() - usize::from(sr);
        if n < 3 {
            return Err(diag!(
                "malformed entry `{}` (expected `<selector> <rule> peak|each [sr]`)",
                entry
            ));
        }
        let selector = unescape_selector(t[0])?;
        if !methods.contains(&selector) {
            return Err(diag!(
                "`{}`: `{}` is not one of the methods of the class",
                entry,
                selector
            ));
        }
        if out.iter().any(|m| m.selector == selector) {
            return Err(diag!("method `{}` is listed twice", selector));
        }
        let kind = match t[n - 1] {
            "peak" => MsgHeapKind::Peak,
            "each" => MsgHeapKind::Each,
            k => {
                return Err(diag!(
                    "`{}`: the kind `{}` is not `peak` or `each`",
                    entry,
                    k
                ))
            }
        };
        let rule = SizeRule::parse(&t[1..n - 1].join(" "))
            .map_err(|e| diag!("`{}`: {}", entry, e.text()))?;
        if sr && !matches!(rule, SizeRule::Affine { .. }) {
            return Err(diag!(
                "`{}`: `sr` scales an argument, and the rule has none",
                entry
            ));
        }
        out.push(MsgHeap {
            selector,
            rule,
            kind,
            per_sample_rate: sr,
        });
    }
    out.sort_by_key(|m| methods.iter().position(|s| *s == m.selector));
    Ok(out)
}

/// Parse the `flags` value: entries joined by ` ; `, each `<flag> heap <rule>`, `<flag> heap <rule> sr` or
/// `<flag> refused` ([`FlagRule`]), or `<flag> <flag> pair A B C D` ([`FlagPair`], two flags of `heap` entries before
/// it, the pair listed once), the flag a word of a `-` and at least one more character (escaped as a selector is),
/// listed once; a `heap` rule is a `const N` or reads `arg0`, the flag's float, the one atom it is measured with.
/// `arg0 * a + ilog2 * e [+ d] within LO HI`, the tokens of a `flags` entry after `<flag> heap` ([`FlagRule::HeapLog2`]):
/// integers `a`, `e`, `d`, and `LO <= HI` finite.
fn parse_heap_log2(entry: &str, t: &[&str]) -> Result<FlagRule, Diag> {
    let bad = || {
        diag!(
            "`{}`: an `ilog2` rule is `arg0 * a + ilog2 * e [+ d] within LO HI`",
            entry
        )
    };
    let int = |s: &str| s.parse::<i64>().map_err(|_| bad());
    let num = |s: &str| s.parse::<u32>().map_err(|_| bad());
    let (mul, log2_mul, add, lo, hi) = match t {
        ["arg0", "*", a, "+", "ilog2", "*", e, "within", lo, hi] => (int(a)?, int(e)?, 0, *lo, *hi),
        ["arg0", "*", a, "+", "ilog2", "*", e, "+", d, "within", lo, hi] => {
            (int(a)?, int(e)?, int(d)?, *lo, *hi)
        }
        _ => return Err(bad()),
    };
    let within = (num(lo)?, num(hi)?);
    if within.0 > within.1 || within.0 < 1 {
        return Err(bad());
    }
    Ok(FlagRule::HeapLog2 {
        mul,
        log2_mul,
        add,
        within,
    })
}

fn parse_flags(v: &str) -> Result<(Vec<CtorFlag>, Vec<FlagPair>), Diag> {
    let mut out: Vec<CtorFlag> = Vec::new();
    let mut pairs: Vec<FlagPair> = Vec::new();
    for entry in v.split(';').map(str::trim) {
        let t: Vec<&str> = entry.split_whitespace().collect();
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `<flag> heap <rule> [sr]`, `<flag> refused` or `<flag> <flag> pair A \
                 B C D`)",
                entry
            )
        };
        if t.len() < 2 {
            return Err(malformed());
        }
        let as_flag = |tok: &str| -> Result<String, Diag> {
            let flag = unescape_selector(tok)?;
            if flag.len() < 2 || !flag.starts_with('-') {
                return Err(diag!("`{}`: `{}` is not a flag `-<word>`", entry, tok));
            }
            Ok(flag)
        };
        let flag = as_flag(t[0])?;
        if t.get(2) == Some(&"pair") {
            let other = as_flag(t[1])?;
            let [_, _, _, a, b, c, d] = t.as_slice() else {
                return Err(malformed());
            };
            let mut coef = [0i64; 4];
            for (k, s) in coef.iter_mut().zip([a, b, c, d]) {
                *k = s
                    .parse::<i64>()
                    .map_err(|_| diag!("`{}`: `{}` is not an integer", entry, s))?;
            }
            for f in [&flag, &other] {
                if !out.iter().any(|e| e.flag == *f && e.rule.sizes_heap()) {
                    return Err(diag!(
                        "`{}`: `{}` has no `heap` entry before the pair",
                        entry,
                        f
                    ));
                }
            }
            if flag == other
                || pairs
                    .iter()
                    .any(|p| p.flags.contains(&flag) && p.flags.contains(&other))
            {
                return Err(diag!("the pair `{} {}` is listed twice", flag, other));
            }
            pairs.push(FlagPair {
                flags: [flag, other],
                coef,
            });
            continue;
        }
        if out.iter().any(|f| f.flag == flag) {
            return Err(diag!("flag `{}` is listed twice", flag));
        }
        let rule = match t[1] {
            "refused" if t.len() == 2 => FlagRule::Refused,
            "hangs" if t.len() == 2 => FlagRule::Hangs,
            "heap" if t.contains(&"ilog2") => parse_heap_log2(entry, &t[2..])?,
            "heap" => {
                let sr = t.last() == Some(&"sr");
                let n = t.len() - usize::from(sr);
                if n < 3 {
                    return Err(malformed());
                }
                let rule = SizeRule::parse(&t[2..n].join(" "))
                    .map_err(|e| diag!("`{}`: {}", entry, e.text()))?;
                match rule {
                    SizeRule::Const(_) if sr => {
                        return Err(diag!(
                            "`{}`: `sr` scales an argument, and the rule has none",
                            entry
                        ))
                    }
                    SizeRule::Const(_) | SizeRule::Affine { arg: 0, .. } => {}
                    _ => {
                        return Err(diag!(
                            "`{}`: a flag's rule is `const N` or reads `arg0`, the float after the flag",
                            entry
                        ))
                    }
                }
                FlagRule::Heap {
                    rule,
                    per_sample_rate: sr,
                }
            }
            _ => return Err(malformed()),
        };
        out.push(CtorFlag { flag, rule });
    }
    Ok((out, pairs))
}

/// Parse the `heap_args` value: entries joined by ` ; `, each `arg<i> heap <rule>` or `arg<i> upto V heap <rule>`,
/// either with ` sr` after the rule ([`ArgHeap`]), ascending by atom and each atom once; the rule is a `const N`
/// (never with `sr`) or reads `arg<i>`, the entry's own atom, with a slope of 0 or more, and `V` is a non-negative
/// integer.
fn parse_heap_args(v: &str) -> Result<Vec<ArgHeap>, Diag> {
    let mut out: Vec<ArgHeap> = Vec::new();
    for entry in v.split(';').map(str::trim) {
        let t: Vec<&str> = entry.split_whitespace().collect();
        let malformed = || {
            diag!(
                "malformed entry `{}` (expected `arg<i> [upto V] heap <rule> [sr]`)",
                entry
            )
        };
        let arg = t
            .first()
            .and_then(|a| a.strip_prefix("arg"))
            .and_then(|a| a.parse::<usize>().ok())
            .ok_or_else(malformed)?;
        let (upto, at) = match t.get(1) {
            Some(&"upto") => {
                let n = t.get(2).ok_or_else(malformed)?;
                let n = n
                    .parse::<u32>()
                    .map_err(|_| diag!("`{}`: `{}` is not a non-negative integer", entry, n))?;
                (Some(n), 3)
            }
            _ => (None, 1),
        };
        if t.get(at) != Some(&"heap") {
            return Err(malformed());
        }
        let sr = t.last() == Some(&"sr");
        let n = t.len() - usize::from(sr);
        if n < at + 2 {
            return Err(malformed());
        }
        let rule = SizeRule::parse(&t[at + 1..n].join(" "))
            .map_err(|e| diag!("`{}`: {}", entry, e.text()))?;
        match rule {
            SizeRule::Const(_) if sr => {
                return Err(diag!(
                    "`{}`: `sr` scales an argument, and the rule has none",
                    entry
                ))
            }
            SizeRule::Const(_) => {}
            SizeRule::Affine { arg: a, mul, .. } if a == arg && mul >= 0 => {}
            _ => {
                return Err(diag!(
                    "`{}`: the rule is `const N` or reads `arg{}`, the entry's atom, with a slope of 0 or more",
                    entry,
                    arg
                ))
            }
        }
        if out.last().is_some_and(|e| e.arg >= arg) {
            return Err(diag!(
                "`{}`: the entries are ascending by atom, each atom once",
                entry
            ));
        }
        out.push(ArgHeap {
            arg,
            upto,
            rule,
            per_sample_rate: sr,
        });
    }
    Ok(out)
}

/// The selector a descriptor token writes (`tests/tools/ext_descgen.py` `escape_selector`): `""` is the empty selector
/// (`gensym("")`), `\xHH` one byte (lower- or upper-case hex), every other character itself; a `\` that starts no
/// `\xHH`, a `"` elsewhere and bytes that are not UTF-8 are errors. A selector of printable ASCII with none of
/// `\ " ( ) : = ,` is written as it is.
pub(crate) fn unescape_selector(tok: &str) -> Result<String, Diag> {
    if tok == "\"\"" {
        return Ok(String::new());
    }
    let b = tok.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                let hex = (b.get(i + 1) == Some(&b'x'))
                    .then(|| tok.get(i + 2..i + 4))
                    .flatten()
                    .filter(|h| h.bytes().all(|c| c.is_ascii_hexdigit()))
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                match hex {
                    Some(v) => out.push(v),
                    None => return Err(diag!("`{}`: a `\\` starts no `\\xHH` escape", tok)),
                }
                i += 4;
            }
            b'"' => return Err(diag!("`{}`: a `\"` outside the empty selector `\"\"`", tok)),
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| diag!("`{}`: the selector is not UTF-8", tok))
}

/// The value of a `format` line: a positive integer no greater than [`FORMAT_MAX`]. A newer format is refused before
/// any key is checked, so a descriptor written for a newer pdlang names its format rather than the first key it adds.
fn read_format(v: &str) -> Result<u32, Diag> {
    if v.is_empty() {
        return Err("has no value".into());
    }
    if !v.bytes().all(|b| b.is_ascii_digit()) || v.bytes().all(|b| b == b'0') {
        return Err(diag!("`{}` is not a positive integer", v));
    }
    match v.parse::<u32>() {
        Ok(n) if n <= FORMAT_MAX => Ok(n),
        _ => Err(diag!(
            "format {} is newer than this pdlang reads ({}): a newer pdlang reads it",
            v,
            FORMAT_MAX
        )),
    }
}

/// Every key of `vals` is one of `keys`, of a format no later than the descriptor's `format`, and none is repeated.
/// The error is the first offending key and why.
fn check_keys<'a>(
    vals: &[(&'a str, &str)],
    format: u32,
    keys: &[(&str, u32)],
) -> Result<(), (&'a str, String)> {
    for (i, (k, _)) in vals.iter().enumerate() {
        match keys.iter().find(|(name, _)| name == k) {
            None => return Err((k, "unknown key".to_string())),
            Some((_, since)) if *since > format => {
                return Err((
                    k,
                    format!(
                        "a key of format {}, in a descriptor of format {}",
                        since, format
                    ),
                ))
            }
            Some(_) => {}
        }
        if vals[..i].iter().any(|(p, _)| p == k) {
            return Err((k, "repeated".to_string()));
        }
    }
    Ok(())
}

/// Parse and validate one descriptor. The error names the class (when the text has a `class` line) and the key.
pub(crate) fn parse_descriptor(text: &str) -> Result<ExtClass, Diag> {
    let mut vals: Vec<(&str, &str)> = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let (k, v) = match line.split_once(char::is_whitespace) {
            Some((k, v)) => (k, v.trim()),
            None => (line.trim(), ""),
        };
        vals.push((k, v));
    }
    let who = vals
        .iter()
        .find(|(k, _)| *k == "class")
        .map(|(_, v)| *v)
        .filter(|v| !v.is_empty())
        .unwrap_or("(unnamed)")
        .to_string();
    let refuse = |key: &str, why: &str| {
        diag!("descriptor of `{}`: key `{}`: {}", who, key, why).code(Code::ExtDescriptor)
    };
    let desc_format = match vals.iter().find(|(k, _)| *k == "format") {
        None => 1,
        Some((_, v)) => read_format(v).map_err(|e| refuse("format", e.text()))?,
    };
    check_keys(&vals, desc_format, &KEYS).map_err(|(k, e)| refuse(k, &e))?;
    let get = |key: &str| -> Result<&str, Diag> {
        match vals.iter().find(|(k, _)| *k == key) {
            Some((_, v)) if !v.is_empty() => Ok(*v),
            Some(_) => Err(refuse(key, "has no value")),
            None => Err(refuse(key, "missing")),
        }
    };
    let uint = |key: &str| -> Result<u32, Diag> {
        let v = get(key)?;
        v.parse::<u32>()
            .map_err(|_| refuse(key, &format!("`{}` is not a non-negative integer", v)))
    };
    let yes_no = |key: &str| -> Result<bool, Diag> {
        match get(key)? {
            "yes" => Ok(true),
            "no" => Ok(false),
            v => Err(refuse(key, &format!("`{}` is neither `yes` nor `no`", v))),
        }
    };
    let words =
        |key: &str| -> Result<Vec<&str>, Diag> { Ok(get(key)?.split_whitespace().collect()) };

    let name = get("class")?;
    let setup = get("setup")?;
    if setup.split_whitespace().count() != 1 {
        return Err(refuse("setup", "is not one C symbol"));
    }
    let library = get("library")?;
    let pd = words("pd")?.join(" ");
    if pd != PD_LINE {
        return Err(refuse(
            "pd",
            &format!(
                "`{}` is not `{}`: the externals runtime in this compiler is another one",
                pd, PD_LINE
            ),
        ));
    }
    let creation = match words("creation")?.as_slice() {
        ["(none)"] => Vec::new(),
        toks => toks
            .iter()
            .map(|t| {
                CreationType::parse(t).ok_or_else(|| {
                    refuse(
                        "creation",
                        &format!(
                            "`{}` is not A_FLOAT, A_DEFFLOAT, A_SYMBOL, A_DEFSYM or A_GIMME",
                            t
                        ),
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>()?,
    };
    if creation.len() > 1 && creation.contains(&CreationType::Gimme) {
        return Err(refuse(
            "creation",
            "A_GIMME takes the whole argument list, so no other type may be listed with it",
        ));
    }
    let lets = |key: &str, outlet: bool| -> Result<Vec<Let>, Diag> {
        words(key)?
            .iter()
            .map(|t| parse_let(t, outlet, false).map_err(|e| refuse(key, e.text())))
            .collect()
    };
    // An empty `inlets` line is a class with no inlet of its own (`CLASS_NOINLET`, ELSE's `closebang`).
    let inlets = match vals.iter().find(|(k, _)| *k == "inlets") {
        Some((_, "")) => Vec::new(),
        _ => lets("inlets", false)?,
    };
    let outlets = lets("outlets", true)?;
    let methods = match words("methods")?.as_slice() {
        ["(none)"] => Vec::new(),
        toks => toks
            .iter()
            .map(|t| parse_method(t).map_err(|e| refuse("methods", e.text())))
            .collect::<Result<Vec<_>, _>>()?,
    };
    let symbol_methods = words("methods")?
        .iter()
        .filter_map(|t| t.strip_suffix("(s)"))
        .map(|sel| unescape_selector(sel).map_err(|e| refuse("methods", e.text())))
        .collect::<Result<Vec<_>, _>>()?;
    let size = uint("size")?;
    if size == 0 {
        return Err(refuse("size", "is 0"));
    }
    let heap_ctor =
        SizeRule::parse(get("heap_ctor")?).map_err(|e| refuse("heap_ctor", e.text()))?;
    if yes_no("alloc_in_perform")? {
        return Err(refuse(
            "alloc_in_perform",
            "`yes`: an external that allocates in `perform` is not supported",
        ));
    }
    let variadic = get("variadic")?;
    let table = match variadic.strip_prefix("table") {
        _ if variadic == "none" => Vec::new(),
        Some(rows) if rows.starts_with(' ') => parse_table(rows, &creation, &inlets, &outlets)
            .map_err(|e| refuse("variadic", e.text()))?,
        _ => {
            return Err(refuse(
                "variadic",
                &format!(
                    "`{}`: only `none` and a `table` of the measured lets are supported",
                    variadic
                ),
            ))
        }
    };
    let inlet_scalars = if vals.iter().any(|(k, _)| *k == "inlet_scalars") {
        parse_inlet_scalars(get("inlet_scalars")?, &inlets, &creation, "the class")
            .map_err(|e| refuse("inlet_scalars", e.text()))?
    } else {
        Vec::new()
    };
    let mut proxies = if vals.iter().any(|(k, _)| *k == "proxy_inlets") {
        parse_proxy_inlets(get("proxy_inlets")?, &inlets, "the class")
            .map_err(|e| refuse("proxy_inlets", e.text()))?
    } else {
        Vec::new()
    };
    let sends = if vals.iter().any(|(k, _)| *k == "sends") {
        Some(
            parse_sends_line(get("sends")?, &methods, &outlets, &mut proxies, "the class")
                .map_err(|e| refuse("sends", e.text()))?,
        )
    } else {
        None
    };
    let close_sends = if vals.iter().any(|(k, _)| *k == "close_sends") {
        Some(
            parse_close_sends(get("close_sends")?, &methods, &outlets)
                .map_err(|e| refuse("close_sends", e.text()))?,
        )
    } else {
        None
    };
    let multiout = if vals.iter().any(|(k, _)| *k == "multiout") {
        Some(
            parse_multiout(get("multiout")?, &inlets, &outlets, &methods)
                .map_err(|e| refuse("multiout", e.text()))?,
        )
    } else {
        None
    };
    let letvalues = if vals.iter().any(|(k, _)| *k == "letvalues") {
        parse_letvalues(get("letvalues")?, &creation).map_err(|e| refuse("letvalues", e.text()))?
    } else {
        Vec::new()
    };
    let msgheap = if vals.iter().any(|(k, _)| *k == "msgheap") {
        parse_msgheap(get("msgheap")?, &methods).map_err(|e| refuse("msgheap", e.text()))?
    } else {
        Vec::new()
    };
    let (flags, flag_pairs) = if vals.iter().any(|(k, _)| *k == "flags") {
        parse_flags(get("flags")?).map_err(|e| refuse("flags", e.text()))?
    } else {
        (Vec::new(), Vec::new())
    };
    let heap_args = if vals.iter().any(|(k, _)| *k == "heap_args") {
        parse_heap_args(get("heap_args")?).map_err(|e| refuse("heap_args", e.text()))?
    } else {
        Vec::new()
    };
    let mut table_method = None;
    let mut table_atoms = Vec::new();
    let (tables, table_channel) = match vals.iter().any(|(k, _)| *k == "tables") {
        false => (false, false),
        true => match get("tables")?.split_whitespace().collect::<Vec<_>>()[..] {
            ["creation"] => (true, false),
            ["creation", "ch"] => (true, true),
            ["method", sel, ref rest @ ..]
                if desc_format >= 10 && rest.is_empty()
                    || desc_format >= 14 && rest.len() > 1 && rest[0] == "atoms" =>
            {
                let sel = unescape_selector(sel).map_err(|e| refuse("tables", e.text()))?;
                if !methods.contains(&sel) {
                    return Err(refuse(
                        "tables",
                        &format!("`method {}`: `{}` is not a method of the class", sel, sel),
                    ));
                }
                for k in rest.iter().skip(1) {
                    match k.parse::<usize>() {
                        Ok(k) if table_atoms.last().is_none_or(|l| *l < k) => table_atoms.push(k),
                        _ => {
                            return Err(refuse(
                                "tables",
                                &format!(
                                    "`{}`: the atoms are positions of the message, ascending",
                                    get("tables")?
                                ),
                            ))
                        }
                    }
                }
                table_method = Some(sel);
                (false, false)
            }
            _ => {
                return Err(refuse(
                    "tables",
                    &format!(
                        "`{}`: only `creation`, `creation ch`, (format 10) `method <selector>` and (format 14) \
                         `method <selector> atoms <k>...` are supported",
                        get("tables")?
                    ),
                ))
            }
        },
    };
    let aliases: Vec<String> = if vals.iter().any(|(k, _)| *k == "aliases") {
        get("aliases")?
            .split_whitespace()
            .map(unescape_selector)
            .collect::<Result<_, _>>()
            .map_err(|e| refuse("aliases", e.text()))?
    } else {
        Vec::new()
    };
    let fft = if vals.iter().any(|(k, _)| *k == "fft_points") {
        Some(
            parse_fft_points(get("fft_points")?, &methods)
                .map_err(|e| refuse("fft_points", e.text()))?,
        )
    } else {
        None
    };
    let words = if vals.iter().any(|(k, _)| *k == "words") {
        parse_words(get("words")?).map_err(|e| refuse("words", e.text()))?
    } else {
        Vec::new()
    };
    let heap_shape = if vals.iter().any(|(k, _)| *k == "heap_shape") {
        let terms =
            parse_heap_shape(get("heap_shape")?).map_err(|e| refuse("heap_shape", e.text()))?;
        for t in &terms {
            let bad = match t.count {
                ShapeCount::Words if words.is_empty() => {
                    Some("a `words` term needs a `words` line".to_string())
                }
                ShapeCount::Arg { arg, .. }
                    if creation != [CreationType::Gimme]
                        && !creation.get(arg).is_some_and(|c| c.is_float()) =>
                {
                    Some(format!(
                        "creation argument {} is not one of the constructor's float arguments",
                        arg
                    ))
                }
                _ => None,
            };
            if let Some(why) = bad {
                return Err(refuse("heap_shape", &why));
            }
        }
        terms
    } else {
        Vec::new()
    };
    if desc_format < 10
        && flags
            .iter()
            .any(|f| matches!(f.rule, FlagRule::HeapLog2 { .. }))
    {
        return Err(refuse(
            "flags",
            &format!(
                "an `ilog2` rule is of format 10, and the descriptor declares format {}",
                desc_format
            ),
        ));
    }
    let heap_sr = if vals.iter().any(|(k, _)| *k == "heap_sr") {
        uint("heap_sr")?
    } else {
        0
    };
    let leaks = if vals.iter().any(|(k, _)| *k == "leaks") {
        parse_leaks(get("leaks")?, &methods).map_err(|e| refuse("leaks", e.text()))?
    } else {
        Vec::new()
    };
    let needs = if vals.iter().any(|(k, _)| *k == "needs") {
        let v = get("needs")?;
        let mut w = v.split_whitespace().map(str::to_string);
        let function = w.next().unwrap_or_default();
        let makers: Vec<String> = w.collect();
        let ident = |s: &str| {
            s.chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !ident(&function) || makers.is_empty() {
            return Err(refuse(
                "needs",
                &format!(
                    "`{}`: want `<function> <class>...`, the function a C name and at least one class",
                    v
                ),
            ));
        }
        Some(Needs { function, makers })
    } else {
        None
    };
    if desc_format < 9 && flags.iter().any(|f| f.rule == FlagRule::Hangs) {
        return Err(refuse(
            "flags",
            &format!(
                "a `hangs` entry is of format 9, and the descriptor declares format {}",
                desc_format
            ),
        ));
    }
    let heap_pow2 = if vals.iter().any(|(k, _)| *k == "heap_pow2") {
        let h = parse_heap_pow2(get("heap_pow2")?).map_err(|e| refuse("heap_pow2", e.text()))?;
        let bare: f64 = h.add as f64
            + h.terms
                .iter()
                .map(|t| {
                    t.mul as f64
                        * if t.pow2 {
                            2f64.powi(t.default as i32)
                        } else {
                            t.default as f64
                        }
                })
                .sum::<f64>();
        if heap_ctor != SizeRule::Const(bare as i64) {
            return Err(refuse(
                "heap_ctor",
                &format!(
                    "is not `const {}`, the `heap_pow2` line's heap with no creation atom",
                    bare
                ),
            ));
        }
        Some(h)
    } else {
        None
    };
    let mut cls = ExtClass {
        name: name.to_string(),
        setup: setup.to_string(),
        library: library.to_string(),
        creation,
        inlets,
        outlets,
        methods,
        size,
        heap_ctor,
        heap_msg: uint("heap_msg")?,
        clocks: uint("clocks")?,
        emits_from_perform: yes_no("emits_from_perform")?,
        inlet_scalars,
        sends,
        close_sends,
        proxies,
        table,
        multiout,
        letvalues,
        letshapes: Vec::new(),
        listsends: Vec::new(),
        symatoms: Vec::new(),
        outshapes: Vec::new(),
        echoparts: Vec::new(),
        echowhole: false,
        stored: None,
        msgheap,
        flags,
        flag_pairs,
        heap_args,
        heap_sr,
        tables,
        table_channel,
        symbol_methods,
        leaks,
        needs,
        heap_pow2,
        table_method,
        table_atoms,
        aliases,
        fft,
        words,
        heap_shape,
    };
    // before `letshapes`, whose rows give their own `outshapes` when the class has the line
    if vals.iter().any(|(k, _)| *k == "outshapes") {
        cls.outshapes = parse_outshapes(get("outshapes")?, cls.outlets.len())
            .map_err(|e| refuse("outshapes", e.text()))?;
    }
    if vals.iter().any(|(k, _)| *k == "letshapes") {
        cls.letshapes =
            parse_letshapes(get("letshapes")?, &cls).map_err(|e| refuse("letshapes", e.text()))?;
    }
    if !cls.table.is_empty() {
        parse_table_parts(variadic, &mut cls).map_err(|e| refuse("variadic", e.text()))?;
        let new = |r: &ShapeRow| r.lets.is_some() || r.args.contains(&RowAtom::Any);
        if desc_format < TABLE_LETS_FORMAT && cls.table.iter().any(new) {
            return Err(refuse(
                "variadic",
                &format!(
                    "a table row with a `*` or a `heap` is of format {}, and the descriptor declares format {}",
                    TABLE_LETS_FORMAT, desc_format
                ),
            ));
        }
    }
    let sel_class = |shapes: &[(usize, Vec<OutShape>)]| {
        shapes
            .iter()
            .any(|(_, ss)| ss.iter().any(|s| !matches!(s.sel, OutSel::Const(_))))
    };
    if desc_format < OUTSHAPES_SEL_FORMAT {
        let key = if sel_class(&cls.outshapes) {
            Some("outshapes")
        } else if cls.letshapes.iter().any(|r| sel_class(&r.outshapes)) {
            Some("letshapes")
        // a table row's shapes need no check: they are of a later format
        } else {
            None
        };
        if let Some(key) = key {
            return Err(refuse(
                key,
                &format!(
                    "a `(s)` or `(n)` selector is of format {}, and the descriptor declares format {}",
                    OUTSHAPES_SEL_FORMAT, desc_format
                ),
            ));
        }
    }
    if vals.iter().any(|(k, _)| *k == "echoparts") {
        let v = get("echoparts")?;
        (cls.echoparts, cls.echowhole) =
            parse_echoparts(v, &cls).map_err(|e| refuse("echoparts", e.text()))?;
        let new = |w: &str| w == "*" || w == "whole";
        if desc_format < ECHOPARTS_WHOLE_FORMAT && v.split_whitespace().any(new) {
            return Err(refuse(
                "echoparts",
                &format!(
                    "`*` and `whole` are of format {}, and the descriptor declares format {}",
                    ECHOPARTS_WHOLE_FORMAT, desc_format
                ),
            ));
        }
    }
    if vals.iter().any(|(k, _)| *k == "stored") {
        let st = parse_stored(get("stored")?, &cls).map_err(|e| refuse("stored", e.text()))?;
        if desc_format < STORED_BANG_FORMAT && st.on_bang {
            return Err(refuse(
                "stored",
                &format!(
                    "`bang` as the line's first word is of format {}, and the descriptor declares format {}",
                    STORED_BANG_FORMAT, desc_format
                ),
            ));
        }
        cls.stored = Some(st);
    }
    if vals.iter().any(|(k, _)| *k == "listsends") {
        cls.listsends =
            parse_listsends(get("listsends")?, &cls).map_err(|e| refuse("listsends", e.text()))?;
        if !cls.echoparts.is_empty() && cls.listsends.iter().any(|r| r.selector == "list") {
            if !cls.echowhole || cls.echoparts.len() < cls.outlets.len() {
                return Err(refuse(
                    "echoparts",
                    "beside a `listsends` entry of the `list` method the line gives every outlet, `whole`",
                ));
            }
            if desc_format < ECHOPARTS_LIST_FORMAT {
                return Err(refuse(
                    "echoparts",
                    &format!(
                        "the line beside a `listsends` entry of the `list` method is of format {}, and the descriptor \
                         declares format {}",
                        ECHOPARTS_LIST_FORMAT, desc_format
                    ),
                ));
            }
        }
    }
    if vals.iter().any(|(k, _)| *k == "symatoms") {
        let v = get("symatoms")?;
        cls.symatoms = parse_symatoms(v, &cls.methods).map_err(|e| refuse("symatoms", e.text()))?;
        if desc_format < SYMATOMS_ALL_FORMAT && v.split_whitespace().any(|e| e.ends_with("=*")) {
            return Err(refuse(
                "symatoms",
                &format!(
                    "a `<slot>=*` entry is of format {}, and the descriptor declares format {}",
                    SYMATOMS_ALL_FORMAT, desc_format
                ),
            ));
        }
        let dealt = cls
            .listsends
            .iter()
            .any(|r| r.selector == "list" && r.kind.names_atoms())
            && cls
                .symatoms
                .iter()
                .any(|(s, _)| s == "list" || s == "anything");
        if desc_format < SYMATOMS_DEALT_FORMAT && dealt {
            return Err(refuse(
                "symatoms",
                &format!(
                    "a `list` or `anything` entry beside a `listsends` rule that names the atoms sent is of format \
                     {}, and the descriptor declares format {}",
                    SYMATOMS_DEALT_FORMAT, desc_format
                ),
            ));
        }
    }
    Ok(cls)
}

/// The most atoms of one `outshapes` shape: the outlet hook's buffer (`PDLANG_EXT_OUTLET_MAX` in
/// externals/extrt/extrt.c, [`LIST_OUTLET_MAX`]), so no message a shape gives is clipped.
pub(crate) const OUTSHAPE_ATOMS_MAX: usize = LIST_OUTLET_MAX;
/// The most shapes of one outlet of an `outshapes` line.
pub(crate) const OUTSHAPES_MAX: usize = 32;

/// One run of an `outshapes` shape's atoms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutAtom {
    /// `f<n>`: n floats.
    Floats(usize),
    /// `s<n>`: n symbols the class was given (a message's atom or a creation atom, sent on).
    Given(usize),
    /// `c<name>`: one symbol of the class's own C, the same whatever it was given.
    Const(String),
    /// `n<n>`: n symbols the class makes at run time.
    Made(usize),
}

/// The selector of an `outshapes` shape (format 17 adds the two classes).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OutSel {
    /// A constant of the class's C: Pd's `bang`, `float`, `symbol`, `list`, or an `anything`'s own (`mantissa`).
    Const(String),
    /// `(s)`: a symbol the class was given, sent on as the selector (`symbol2any`'s `foo` for `symbol foo`).
    Given,
    /// `(n)`: a symbol the class makes at run time, as the selector.
    Made,
}

impl OutSel {
    /// The selector as the descriptor writes it: the constant, `(s)` or `(n)`.
    pub fn as_str(&self) -> &str {
        match self {
            OutSel::Const(s) => s,
            OutSel::Given => "(s)",
            OutSel::Made => "(n)",
        }
    }
}

impl std::fmt::Display for OutSel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One message an outlet sends, as the `outshapes` line gives it: `<selector>:<atoms>`, the atoms runs of
/// [`OutAtom`] joined by `+` (`mantissa:f23`, `tag:s1+ck+f1`), `-` for none (`bang:-`); the selector a constant or
/// one of the classes `(s)` and `(n)` ([`OutSel`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutShape {
    pub sel: OutSel,
    pub atoms: Vec<OutAtom>,
}

impl OutShape {
    /// Whether the selector is one the class was given (`(s)`).
    pub fn given_sel(&self) -> bool {
        self.sel == OutSel::Given
    }

    /// The shape's float count when every atom is a float (`Some(0)` for none), else None.
    pub fn floats(&self) -> Option<usize> {
        self.atoms.iter().try_fold(0, |n, a| match a {
            OutAtom::Floats(k) => Some(n + k),
            _ => None,
        })
    }

    /// The shape's atom count.
    pub fn len(&self) -> usize {
        self.atoms
            .iter()
            .map(|a| match a {
                OutAtom::Floats(k) | OutAtom::Given(k) | OutAtom::Made(k) => *k,
                OutAtom::Const(_) => 1,
            })
            .sum()
    }

    /// Whether the shape has no atom.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Whether the class makes one of the shape's symbols at run time (an `n` run or the `(n)` selector).
    pub fn makes_symbol(&self) -> bool {
        self.sel == OutSel::Made || self.atoms.iter().any(|a| matches!(a, OutAtom::Made(_)))
    }
}

/// Parse the `outshapes` value ([`ExtClass::outshapes`]) of a class of `outlets` outlets: entries separated by spaces,
/// each `<outlet>=<shape>[,<shape>...]`, a shape `<selector>:<atoms>` ([`OutShape`]), the selector `(s)`, `(n)` or a
/// constant ([`OutSel`]). The refusals name the entry: one
/// not of that form (an empty selector, or one holding `:`, `=` or `,`, or `(` or `)` but as `(s)` / `(n)`; a run not
/// `f<n>`, `s<n>`, `n<n>` with n a
/// positive plain decimal, nor `c<name>`), an outlet past the class's or given twice, a shape given twice on one
/// outlet, one of more than [`OUTSHAPE_ATOMS_MAX`] atoms, more than [`OUTSHAPES_MAX`] shapes on one outlet.
fn parse_outshapes(v: &str, outlets: usize) -> Result<Vec<(usize, Vec<OutShape>)>, Diag> {
    let mut out: Vec<(usize, Vec<OutShape>)> = Vec::new();
    for entry in v.split_whitespace() {
        let form = || {
            diag!(
                "`{}`: an entry is `<outlet>=<selector>:<atoms>[,<selector>:<atoms>...]`, the atoms `-` or runs of \
                 `f<n>`, `s<n>`, `n<n>` and `c<name>` joined by `+`",
                entry
            )
        };
        let (o, shapes) = entry.split_once('=').ok_or_else(form)?;
        let o = plain_index(o).ok_or_else(form)?;
        if o >= outlets {
            return Err(diag!(
                "`{}`: outlet {} is past the class's {} outlet(s)",
                entry,
                o,
                outlets
            ));
        }
        if out.iter().any(|(k, _)| *k == o) {
            return Err(diag!("`{}`: outlet {} is given twice", entry, o));
        }
        let mut list: Vec<OutShape> = Vec::new();
        for shape in shapes.split(',') {
            let (sel, atoms) = shape.split_once(':').ok_or_else(form)?;
            if sel.is_empty() || sel.contains('=') || atoms.contains(':') {
                return Err(form());
            }
            // a literal selector never holds `(` or `)` (the writer escapes them), so `(s)` / `(n)` are classes
            let sel = match sel {
                "(s)" => OutSel::Given,
                "(n)" => OutSel::Made,
                _ if sel.contains(['(', ')']) => return Err(form()),
                _ => OutSel::Const(sel.to_string()),
            };
            let mut runs = Vec::new();
            if atoms != "-" {
                for run in atoms.split('+') {
                    let count = |t: &str| plain_index(t).filter(|n| *n > 0);
                    let a = match run.split_at(run.chars().next().map_or(0, char::len_utf8)) {
                        ("f", n) => count(n).map(OutAtom::Floats),
                        ("s", n) => count(n).map(OutAtom::Given),
                        ("n", n) => count(n).map(OutAtom::Made),
                        ("c", name) if !name.is_empty() => Some(OutAtom::Const(name.to_string())),
                        _ => None,
                    };
                    runs.push(a.ok_or_else(form)?);
                }
            }
            let s = OutShape { sel, atoms: runs };
            if s.len() > OUTSHAPE_ATOMS_MAX {
                return Err(diag!(
                    "`{}`: the shape `{}` has {} atoms, past the {} of one",
                    entry,
                    shape,
                    s.len(),
                    OUTSHAPE_ATOMS_MAX
                ));
            }
            if list.contains(&s) {
                return Err(diag!("`{}`: the shape `{}` is given twice", entry, shape));
            }
            list.push(s);
        }
        if list.len() > OUTSHAPES_MAX {
            return Err(diag!(
                "`{}`: outlet {} has {} shapes, past the {} of one outlet",
                entry,
                o,
                list.len(),
                OUTSHAPES_MAX
            ));
        }
        out.push((o, list));
    }
    out.sort_by_key(|(o, _)| *o);
    Ok(out)
}

/// Parse the `echoparts` value ([`ExtClass::echoparts`]) of the class `cls`, its `outshapes` and `letshapes` read:
/// outlets separated by spaces, one or more, or `*` for every outlet of the class's line, of each `letshapes` row and of
/// each `variadic table` row with parts, then `whole` ([`ExtClass::echowhole`]) or nothing. The refusals name the
/// entry: one that is no plain index, an outlet past the class's, one given twice, or one an `outshapes` entry (the
/// class's or a `letshapes` row's) gives too.
fn parse_echoparts(v: &str, cls: &ExtClass) -> Result<(Vec<usize>, bool), Diag> {
    let mut out: Vec<usize> = Vec::new();
    let mut words: Vec<&str> = v.split_whitespace().collect();
    let whole = words.last() == Some(&"whole");
    if whole {
        words.pop();
    }
    let rows = cls.letshapes.iter().map(|r| r.outlets.len());
    let table = cls.table.iter().filter_map(|r| r.lets.as_ref());
    let most = rows
        .chain(table.map(|l| l.outlets.len()))
        .chain([cls.outlets.len()])
        .max()
        .unwrap_or(0);
    if words == ["*"] {
        if !cls.outshapes.is_empty() {
            return Err(diag!("`*`: the class has an `outshapes` line too"));
        }
        return Ok(((0..most).collect(), whole));
    }
    for entry in words {
        let o = plain_index(entry)
            .ok_or_else(|| diag!("`{}`: an entry is an outlet's index", entry))?;
        if o >= cls.outlets.len() {
            return Err(diag!(
                "`{}`: outlet {} is past the class's {} outlet(s)",
                entry,
                o,
                cls.outlets.len()
            ));
        }
        if out.contains(&o) {
            return Err(diag!("`{}`: outlet {} is given twice", entry, o));
        }
        let rows = cls.letshapes.iter().flat_map(|r| &r.outshapes);
        if cls.outshapes.iter().chain(rows).any(|(k, _)| *k == o) {
            return Err(diag!(
                "`{}`: outlet {} has an `outshapes` entry too",
                entry,
                o
            ));
        }
        out.push(o);
    }
    if out.is_empty() {
        return Err(diag!("no outlet"));
    }
    out.sort_unstable();
    Ok((out, whole))
}

/// The `stored` line of a class that keeps the last message an inlet got and sends it later (docs/DESIGN-externals.md
/// 2.13, "Messages stored and sent later"): `stored <when> <map> [bang] [set] [zero]`, or `stored bang <map> [args]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored {
    /// `<when>` is `clock`: a method call sends its own message or nothing and the class's clocks what it kept (ELSE's
    /// `limit`). Else it is `call`, every method call may send what each inlet kept (ELSE's `hot`), or `bang`.
    pub clock: bool,
    /// `<when>` is `bang` (format 21; ELSE's `changed`): a bang into the first inlet, which is not kept, sends the last
    /// message kept, whichever inlet got it; any other message into the first inlet is kept and sent itself or not at
    /// all; one into another inlet is kept and sends nothing. Each is kept as Pd's defaults hand it to an `anything`
    /// method, a `list` of one atom as it is.
    pub on_bang: bool,
    /// `args`: until it gets a message a box of a `bang` line keeps the one its creation atoms spell.
    pub args: bool,
    /// `<map>`: the (outlet, inlet) pairs, ascending, each outlet sending what the inlet kept (of a `bang` line what any
    /// of its inlets did); `None` for `*=*`, every outlet the inlet of its number.
    pub map: Option<Vec<(usize, usize)>>,
    /// `bang`: a bang is kept and sent as any message is; without it a bang is not kept.
    pub bang: bool,
    /// `set`: the message `set` keeps the message after it and sends none of its own.
    pub set: bool,
    /// `zero`: an inlet that has kept nothing yet sends the float 0.
    pub zero: bool,
}

impl Stored {
    /// The inlet whose kept message `outlet` sends, the first of them for a `bang` line, if the line gives the outlet.
    pub fn inlet_of(&self, outlet: usize) -> Option<usize> {
        match &self.map {
            None => Some(outlet),
            Some(m) => m.iter().find(|(o, _)| *o == outlet).map(|(_, i)| *i),
        }
    }

    /// Does `outlet` send what the inlet `inlet` kept?
    pub fn sends(&self, outlet: usize, inlet: usize) -> bool {
        match &self.map {
            None => outlet == inlet,
            Some(m) => m.contains(&(outlet, inlet)),
        }
    }
}

/// Parse the `stored` value ([`Stored`]) of the class `cls`, its `outshapes`, `letshapes` and `echoparts` read. The
/// refusals name the part: a `<when>` or a flag of another name, a map entry of another form, one past the class's lets,
/// an outlet given twice (with one inlet, for `bang`) or one another line gives the messages of, a flag out of order,
/// `clock` for a class with no clock, and `bang` for one with no `bang` method or with a `list` one.
fn parse_stored(v: &str, cls: &ExtClass) -> Result<Stored, Diag> {
    let mut words = v.split_whitespace();
    let when = words.next().unwrap_or("");
    if !matches!(when, "call" | "clock" | "bang") {
        return Err(diag!(
            "`{}`: the line starts with `call`, `clock` or `bang`",
            when
        ));
    }
    if when == "clock" && cls.clocks == 0 {
        return Err(diag!("`clock`: the class has no clock"));
    }
    let on_bang = when == "bang";
    let has = |s: &str| cls.methods.iter().any(|m| m == s);
    if on_bang && (!has("bang") || has("list")) {
        return Err(diag!(
            "`bang`: the class has no `bang` method, or a `list` one"
        ));
    }
    let entries = words
        .next()
        .ok_or_else(|| diag!("no `<outlet>=<inlet>` map"))?;
    let map = if entries == "*=*" {
        None
    } else {
        let mut m: Vec<(usize, usize)> = Vec::new();
        for entry in entries.split(',') {
            let (o, i) = entry
                .split_once('=')
                .and_then(|(o, i)| Some((plain_index(o)?, plain_index(i)?)))
                .ok_or_else(|| {
                    diag!(
                        "`{}`: the map is `*=*` or `<outlet>=<inlet>` entries joined by `,`",
                        entry
                    )
                })?;
            if o >= cls.outlets.len() || i >= cls.inlets.len() {
                return Err(diag!(
                    "`{}`: past the class's {} outlet(s) and {} inlet(s)",
                    entry,
                    cls.outlets.len(),
                    cls.inlets.len()
                ));
            }
            if m.iter().any(|(k, j)| *k == o && (!on_bang || *j == i)) {
                return Err(diag!("`{}`: outlet {} is given twice", entry, o));
            }
            m.push((o, i));
        }
        m.sort_unstable();
        Some(m)
    };
    let flags: Vec<&str> = words.collect();
    if on_bang && !matches!(flags.as_slice(), [] | ["args"]) {
        return Err(diag!(
            "`{}`: after the map of a `bang` line comes `args` or nothing",
            flags.join(" ")
        ));
    }
    let known: &[&str] = if on_bang {
        &["args"]
    } else {
        &["bang", "set", "zero"]
    };
    let mut at = 0;
    for f in &flags {
        match known[at..].iter().position(|k| k == f) {
            Some(i) => at += i + 1,
            None => {
                return Err(diag!(
                    "`{}`: after the map come `bang`, `set` and `zero`, each at most once, in that order",
                    f
                ))
            }
        }
    }
    let st = Stored {
        clock: when == "clock",
        on_bang,
        args: flags.contains(&"args"),
        map,
        bang: flags.contains(&"bang"),
        set: flags.contains(&"set"),
        zero: flags.contains(&"zero"),
    };
    let rows = cls.letshapes.iter().flat_map(|r| &r.outshapes);
    let shaped = cls
        .outshapes
        .iter()
        .chain(rows)
        .map(|(o, _)| (*o, "outshapes"));
    let parts = cls.echoparts.iter().map(|o| (*o, "echoparts"));
    if let Some((o, key)) = shaped.chain(parts).find(|(o, _)| st.inlet_of(*o).is_some()) {
        return Err(diag!("outlet {} has an entry of `{}` too", o, key));
    }
    if st.set && !cls.methods.iter().any(|m| m == "set") {
        return Err(diag!("`set`: the class has no `set` method"));
    }
    Ok(st)
}

/// Parse the `symatoms` value ([`ExtClass::symatoms`]) of a class of the methods `methods`: entries separated by
/// spaces, each `<selector>=<k>[,<k>...]`, the atoms plain indices, ascending, or `<selector>=*`, every atom of the
/// slot's messages (0 to [`SYMATOMS_ALL_ATOMS`] - 1). The refusals name the entry: one not of that form, a selector
/// that is no method of the class or one given twice, atoms not ascending.
fn parse_symatoms(v: &str, methods: &[String]) -> Result<Vec<(String, Vec<usize>)>, Diag> {
    let mut out: Vec<(String, Vec<usize>)> = Vec::new();
    for entry in v.split_whitespace() {
        let form = || {
            diag!(
                "`{}`: an entry is `<selector>=<atom>[,<atom>...]`, the atoms ascending",
                entry
            )
        };
        let (sel, ks) = entry.split_once('=').ok_or_else(form)?;
        let sel = unescape_selector(sel)?;
        let mut atoms: Vec<usize> = Vec::new();
        if ks == "*" {
            atoms.extend(0..SYMATOMS_ALL_ATOMS);
        } else {
            for k in ks.split(',') {
                match plain_index(k) {
                    Some(k) if atoms.last().is_none_or(|l| *l < k) => atoms.push(k),
                    _ => return Err(form()),
                }
            }
        }
        if !methods.contains(&sel) {
            return Err(diag!("`{}`: `{}` is not a method of the class", entry, sel));
        }
        if out.iter().any(|(s, _)| *s == sel) {
            return Err(diag!("`{}`: the method `{}` is given twice", entry, sel));
        }
        out.push((sel, atoms));
    }
    Ok(out)
}

/// The forms of the `listsends` rules, as a refusal of a malformed one quotes them.
const LIST_RULE_FORMS: [(&str, &str); 6] = [
    ("each", "each:<outlet>[,<outlet>...]"),
    ("one", "one:<outlet>|<outlet>..."),
    ("widest", "widest:<outlet>"),
    ("groups", "groups:<atom>:<inlet>"),
    ("split", "split:<atom>:<inlet>"),
    ("deal", "deal"),
];

/// A plain decimal index (`0`, `12`; no sign, no leading zero).
fn plain_index(t: &str) -> Option<usize> {
    let n = t.parse::<usize>().ok()?;
    (t == n.to_string()).then_some(n)
}

/// Parse the `listsends` value ([`ListRule`]) of the class `cls`, every other line of it read: entries separated by
/// spaces, each `<selector>=<rule>[@0=<outlet>:<atoms>]`, a rule of [`LIST_RULE_FORMS`]. The refusals name the entry:
/// a class with no `list` method, or no `c:list1` outlet at its lines or a `letshapes` row (the line is for the classes
/// of [`ExtClass::sends_the_list_it_got`]); an entry not of that form; a rule the line does not know; a selector other
/// than `float` and `list`, one that is no method of the class, or one given twice; an outlet past every outlet of the
/// lines, of a `letshapes` row and of a `variadic table` row (`split` sends from outlets 0 and 1); `groups` and `split`
/// on a class with no float inlet (`c:float`) at their inlet, `widest` on one with no inlet 1; an empty list's message
/// longer than the outlet hook carries
/// ([`LIST_OUTLET_MAX`]).
fn parse_listsends(v: &str, cls: &ExtClass) -> Result<Vec<ListRule>, Diag> {
    let outlets_most = std::iter::once(cls.outlets.len())
        .chain(cls.letshapes.iter().map(|s| s.outlets.len()))
        .chain(cls.table.iter().map(|r| r.outlets.len()))
        .max()
        .unwrap_or(0);
    let list1 = std::iter::once(&cls.outlets)
        .chain(cls.letshapes.iter().map(|s| &s.outlets))
        .any(|os| os.iter().any(|o| o.list_len() == Some(1)));
    let mut out: Vec<ListRule> = Vec::new();
    for e in v.split_whitespace() {
        let entry = |why: String| diag!("entry `{}`: {}", e, why);
        if !cls.methods.iter().any(|m| m == "list") {
            return Err(entry(
                "the class has no `list` method, and the line is for a class that sends the list it got".to_string(),
            ));
        }
        if !list1 {
            return Err(entry(
                "the class has no `c:list1` outlet at its lines or a `letshapes` row, and the line is for a class \
                 that sends the list it got"
                    .to_string(),
            ));
        }
        let malformed = || {
            entry(
                "not `<selector>=<rule>`, then `@0=<outlet>:<atoms>` or nothing, a rule `each:<outlet>[,<outlet>...]`, \
                 `one:<outlet>|<outlet>...`, `widest:<outlet>`, `groups:<atom>:<inlet>`, `split:<atom>:<inlet>` or \
                 `deal`"
                    .to_string(),
            )
        };
        let (sel, rest) = e.split_once('=').ok_or_else(malformed)?;
        let (rule, empty) = match rest.split_once("@0=") {
            Some((r, z)) => {
                let k = z
                    .split_once(':')
                    .and_then(|(o, k)| Some((plain_index(o)?, plain_index(k)?)))
                    .ok_or_else(|| entry(format!("`@0={}` is not `@0=<outlet>:<atoms>`", z)))?;
                (r, Some(k))
            }
            None => (rest, None),
        };
        if sel.is_empty() || rule.is_empty() {
            return Err(malformed());
        }
        if sel != "float" && sel != "list" {
            return Err(entry(format!(
                "`{}` is neither `float` nor `list`, the methods a float or a list reaches",
                sel
            )));
        }
        if !cls.methods.iter().any(|m| m == sel) {
            return Err(entry(format!("the class has no `{}` method", sel)));
        }
        if out.iter().any(|r| r.selector == sel) {
            return Err(entry(format!(
                "the selector `{}` has an entry already",
                sel
            )));
        }
        let (name, args) = rule.split_once(':').unwrap_or((rule, ""));
        let form = LIST_RULE_FORMS
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, f)| *f)
            .ok_or_else(|| {
                entry(format!(
                    "`{}` is not a rule of the line ({})",
                    name,
                    LIST_RULE_FORMS
                        .iter()
                        .map(|(n, _)| format!("`{}`", n))
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            })?;
        let bad = || entry(format!("`{}` is not `{}`", rule, form));
        let indexes = |sep: char| -> Result<Vec<usize>, Diag> {
            args.split(sep)
                .map(|t| plain_index(t).ok_or_else(bad))
                .collect()
        };
        let kind = match name {
            "each" => ListKind::Each(indexes(',')?),
            "one" => ListKind::One(indexes('|')?),
            "widest" => ListKind::Widest(plain_index(args).ok_or_else(bad)?),
            "groups" | "split" => match indexes(':')?.as_slice() {
                [a, i] if name == "groups" => ListKind::Groups {
                    arg: *a,
                    inlet: InletIdx::new(*i),
                },
                [a, i] => ListKind::Split {
                    arg: *a,
                    inlet: InletIdx::new(*i),
                },
                _ => return Err(bad()),
            },
            _ if args.is_empty() && !rule.contains(':') => ListKind::Deal,
            _ => return Err(bad()),
        };
        let mut sends: Vec<usize> = match &kind {
            ListKind::Each(os) | ListKind::One(os) => os.clone(),
            ListKind::Widest(o) => vec![*o],
            ListKind::Split { .. } => vec![0, 1],
            ListKind::Groups { .. } | ListKind::Deal => Vec::new(),
        };
        sends.extend(empty.map(|(o, _)| o));
        if let Some(o) = sends.iter().find(|o| **o >= outlets_most) {
            return Err(entry(format!(
                "outlet {} is past the class's outlets ({} at most, at its lines and its rows)",
                o, outlets_most
            )));
        }
        let float_inlet = |i: InletIdx| {
            cls.inlets.get(i.index()) == Some(&Let::Control(Some("float".to_string())))
        };
        match kind {
            ListKind::Groups { inlet, .. } if !float_inlet(inlet) => {
                return Err(entry(format!(
                    "the class has no float inlet {} (`c:float`) to set the group size",
                    inlet
                )))
            }
            ListKind::Split { inlet, .. } if !float_inlet(inlet) => {
                return Err(entry(format!(
                    "the class has no float inlet {} (`c:float`) to set the count",
                    inlet
                )))
            }
            ListKind::Widest(_) if cls.inlets.len() < 2 => {
                return Err(entry(
                    "the class has no inlet 1 to set the right operand".to_string(),
                ))
            }
            _ => {}
        }
        if let Some((_, k)) = empty.filter(|(_, k)| *k > LIST_OUTLET_MAX) {
            return Err(entry(format!(
                "an empty list's message of {} atoms is longer than the {} the outlet hook carries",
                k, LIST_OUTLET_MAX
            )));
        }
        out.push(ListRule {
            selector: sel.to_string(),
            kind,
            empty,
        });
    }
    Ok(out)
}

/// The words that open the parts of a `letshapes` row after its lets, in the order a row writes them.
const LETSHAPE_PARTS: [&str; 5] = ["heap", "scalars", "proxies", "sends", "outshapes"];

/// Parse the `letshapes` value ([`LetShape`]) of the class `cls`, every other line of it read: rows joined by ` ; `,
/// each `arg<i>=<range> in <inlet tokens> out <outlet tokens> heap <bytes>`, then `scalars <entries>` (the
/// `inlet_scalars` grammar), `proxies <entries>` (the `proxy_inlets` grammar), `sends <entries>` (the `sends`
/// grammar, proxy entries included) and `outshapes <entries>` (the `outshapes` grammar), each at most once and in that
/// order, over the row's lets. The refusals name the
/// row: a class with a `words` line, a `variadic table` or a rule of its own over its creation atoms (they give its
/// outlets already), or whose `letvalues` line is not one entry; an atom other than the entry's; a range that is not
/// one, that reaches above [`LETSHAPE_TOP`], that is not above the row before it or that meets the entry's ranges;
/// lets the `inlets` / `outlets` grammar does not read (a list outlet with no length among them) or that make another
/// kind of class than the lines; scalars, proxies, sends or outshapes the row's lets do not take; no `heap`; `sends`
/// on a class with no `sends` line, or none on a class with one; the same of `outshapes` and the class's `outshapes`
/// line.
fn parse_letshapes(v: &str, cls: &ExtClass) -> Result<Vec<LetShape>, Diag> {
    let mut out: Vec<LetShape> = Vec::new();
    for text in v.split(" ; ").map(str::trim) {
        let row = |why: String| diag!("row `{}`: {}", text, why);
        let other = if !cls.words.is_empty() {
            Some("a `words` line")
        } else if !cls.table.is_empty() {
            Some("a `variadic table`")
        } else if CREATION_RULES
            .iter()
            .any(|r| cls.library_name() == r.library && cls.setup == r.setup)
        {
            Some("a rule of its own over its creation atoms")
        } else {
            None
        };
        if let Some(o) = other {
            return Err(row(format!(
                "the class has {}, which gives its outlets already",
                o
            )));
        }
        let lv = match cls.letvalues.as_slice() {
            [lv] => lv,
            [] => return Err(row("the class has no `letvalues` line".to_string())),
            _ => {
                return Err(row(format!(
                    "the class's `letvalues` line (`{}`) has more than one entry, and a row per atom does not give \
                     the heap of their values together",
                    letvalues_text(&cls.letvalues)
                )))
            }
        };
        let malformed = || {
            row("not `arg<i>=<range> in <inlet tokens> out <outlet tokens> heap <bytes>`, then `scalars`, \
                 `proxies` and `sends` entries"
                .to_string())
        };
        let toks: Vec<&str> = text.split_whitespace().collect();
        let (lhs, r) = toks
            .first()
            .and_then(|t| t.split_once('='))
            .ok_or_else(malformed)?;
        let arg = lhs
            .strip_prefix("arg")
            .filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|k| k.parse::<usize>().ok())
            .ok_or_else(malformed)?;
        if arg != lv.arg {
            return Err(row(format!(
                "its atom is creation argument {}, and the `letvalues` entry's is {}",
                arg, lv.arg
            )));
        }
        let range = parse_let_range(r).ok_or_else(|| {
            row(format!(
                "`{}` is not a value or a non-empty range (`<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b`, `a<..<=b`) of \
                 finite numbers",
                r
            ))
        })?;
        if range.hi.0 > LETSHAPE_TOP {
            return Err(row(format!(
                "the range `{}` reaches above {}, the last value the generator measures",
                r, LETSHAPE_TOP
            )));
        }
        if let Some(p) = out.last() {
            if !p.range.below(&range) {
                return Err(row(format!(
                    "the range `{}` is not above the row before it (`{}`)",
                    r,
                    p.range.text()
                )));
            }
        }
        if lv.ranges.iter().any(|x| x.meets(&range)) {
            return Err(row(format!(
                "the range `{}` meets the `letvalues` entry's ranges (`{}`), whose lets are the lines'",
                r,
                letvalues_text(&cls.letvalues)
            )));
        }
        let r = parse_row_lets(&toks[1..], cls, &row, &malformed)?;
        out.push(LetShape {
            range,
            inlets: r.inlets,
            outlets: r.outlets,
            heap: r.heap,
            inlet_scalars: r.inlet_scalars,
            proxies: r.proxies,
            sends: r.sends,
            outshapes: r.outshapes,
        });
    }
    Ok(out)
}

/// Where the lets of a row's tokens `toks` end: at the first of [`LETSHAPE_PARTS`], else at the end.
fn row_lets_end(toks: &[&str]) -> usize {
    toks.iter()
        .position(|t| LETSHAPE_PARTS.contains(t))
        .unwrap_or(toks.len())
}

/// Parse what a `letshapes` row holds after its range and a `variadic table` row after its atoms ([`RowLets`]):
/// `in <inlet tokens> out <outlet tokens> heap <bytes>`, then the other parts of [`LETSHAPE_PARTS`]. `row` makes a
/// refusal that names the row, `malformed` the one of a row not of the line's form.
fn parse_row_lets(
    toks: &[&str],
    cls: &ExtClass,
    row: &dyn Fn(String) -> Diag,
    malformed: &dyn Fn() -> Diag,
) -> Result<RowLets, Diag> {
    if toks.first() != Some(&"in") {
        return Err(malformed());
    }
    let lets_end = row_lets_end(toks);
    let out_at = toks[..lets_end]
        .iter()
        .position(|t| *t == "out")
        .ok_or_else(malformed)?;
    let lets = |ts: &[&str], outlet: bool| -> Result<Vec<Let>, Diag> {
        ts.iter()
            .map(|t| parse_let(t, outlet, false).map_err(|e| row(e.text().to_string())))
            .collect()
    };
    let inlets = lets(&toks[1..out_at], false)?;
    let outlets = lets(&toks[out_at + 1..lets_end], true)?;
    let mut parts: Vec<(&str, Vec<&str>)> = Vec::new();
    for t in &toks[lets_end..] {
        match LETSHAPE_PARTS.iter().position(|p| p == t) {
            Some(i) => {
                let after = parts.last().is_none_or(|(p, _)| {
                    LETSHAPE_PARTS
                        .iter()
                        .position(|q| q == p)
                        .is_some_and(|j| j < i)
                });
                if !after {
                    return Err(malformed());
                }
                parts.push((LETSHAPE_PARTS[i], Vec::new()));
            }
            None => parts.last_mut().ok_or_else(malformed)?.1.push(t),
        }
    }
    let part = |name: &str| {
        parts
            .iter()
            .find(|(p, _)| *p == name)
            .map(|(_, es)| es.join(" "))
    };
    let heap = match part("heap") {
        None => return Err(row("has no `heap`".to_string())),
        Some(h) => h.parse::<u32>().map_err(|_| {
            row(format!(
                "`heap {}`: `{}` is not a non-negative integer",
                h, h
            ))
        })?,
    };
    let (want, got) = (
        lets_kind(&cls.inlets, &cls.outlets, cls.clocks),
        lets_kind(&inlets, &outlets, cls.clocks),
    );
    if got != want {
        return Err(row(format!(
            "its lets make a {} class, and the `inlets` / `outlets` lines (`{}`) a {} one",
            got.word(),
            lets_text(&cls.inlets, &cls.outlets),
            want.word()
        )));
    }
    let inlet_scalars = match part("scalars") {
        None => Vec::new(),
        Some(s) => parse_inlet_scalars(&s, &inlets, &cls.creation, "the row")
            .map_err(|e| row(format!("`scalars`: {}", e)))?,
    };
    let mut proxies = match part("proxies") {
        None => Vec::new(),
        Some(s) => parse_proxy_inlets(&s, &inlets, "the row")
            .map_err(|e| row(format!("`proxies`: {}", e)))?,
    };
    let sends = match (part("sends"), &cls.sends) {
        (Some(s), Some(_)) => Some(
            parse_sends_line(&s, &cls.methods, &outlets, &mut proxies, "the row")
                .map_err(|e| row(format!("`sends`: {}", e)))?,
        ),
        (None, None) => None,
        (Some(_), None) => {
            return Err(row(
                "has `sends` entries, and the class has no `sends` line".to_string(),
            ))
        }
        (None, Some(_)) => {
            return Err(row(
                "has no `sends` entries, and the class has a `sends` line".to_string(),
            ))
        }
    };
    let outshapes = match (part("outshapes"), cls.outshapes.is_empty()) {
        (Some(s), false) => parse_outshapes(&s, outlets.len())
            .map_err(|e| row(format!("`outshapes`: {}", e.text())))?,
        (None, true) => Vec::new(),
        (Some(_), true) => {
            return Err(row(
                "has `outshapes` entries, and the class has no `outshapes` line".to_string(),
            ))
        }
        (None, false) => {
            return Err(row(
                "has no `outshapes` entries, and the class has an `outshapes` line".to_string(),
            ))
        }
    };
    Ok(RowLets {
        inlets,
        outlets,
        heap,
        inlet_scalars,
        proxies,
        sends,
        outshapes,
    })
}

/// Parse the `leaks` value: entries joined by ` ; `, each `<trigger> <call>` ([`Leak`]), the trigger a flag `-<word>` or
/// one of `methods`, the call one of `methods`; each trigger listed once.
fn parse_leaks(v: &str, methods: &[String]) -> Result<Vec<Leak>, Diag> {
    let mut out: Vec<Leak> = Vec::new();
    for entry in v.split(';').map(str::trim) {
        let [trigger, call] = entry.split_whitespace().collect::<Vec<_>>()[..] else {
            return Err(diag!(
                "malformed entry `{}` (expected `<trigger> <call>`)",
                entry
            ));
        };
        let (trigger, call) = (unescape_selector(trigger)?, unescape_selector(call)?);
        if !is_flag_word(&trigger) && !methods.contains(&trigger) {
            return Err(diag!(
                "`{}`: `{}` is neither a flag `-<word>` nor one of the methods of the class",
                entry,
                trigger
            ));
        }
        if !methods.contains(&call) {
            return Err(diag!(
                "`{}`: `{}` is not one of the methods of the class",
                entry,
                call
            ));
        }
        if out.iter().any(|l| l.trigger == trigger) {
            return Err(diag!("trigger `{}` is listed twice", trigger));
        }
        out.push(Leak { trigger, call });
    }
    Ok(out)
}

/// The condition a `multiout` refusal names: ` while no signal reaches its inlet <k>` for an `unconnected=<k>` or
/// `vunconnected=<k>`, nothing without one.
fn multiout_cond(unconnected: Option<usize>) -> String {
    match unconnected {
        Some(k) => format!(" while no signal reaches its inlet {}", k),
        None => String::new(),
    }
}

/// Parse the `multiout` value: `unconnected=<k>` (at most once, first) and `vunconnected=<k>` (at most once, after it
/// or first), each a signal inlet of the class; `args=<n>` (at most once), `arg<i>=<n>` entries (a creation atom each,
/// listed once), `m:<selector>=<n>` and `v:<selector>=<n>` entries (a method of the class each, listed once per
/// form) and `f:<flag>=<n>` entries (a creation flag `-<word>` each, listed once), at least one of these; a class with
/// no signal outlet has no channels to count.
fn parse_multiout(
    v: &str,
    inlets: &[Let],
    outlets: &[Let],
    methods: &[String],
) -> Result<MultiOut, Diag> {
    if !outlets.contains(&Let::Signal) {
        return Err("a class with no signal outlet".into());
    }
    let count = |e: &str, n: &str| {
        n.parse::<usize>()
            .map_err(|_| format!("`{}`: `{}` is not a non-negative integer", e, n))
    };
    let forms =
        "`unconnected=<k>`, `vunconnected=<k>`, `args=<n>`, `arg<i>=<n>`, `m:<selector>=<n>`, \
                 `v:<selector>=<n>` or `f:<flag>=<n>`";
    let method = |e: &str, sel: &str, listed: &[(String, usize)]| {
        let sel = unescape_selector(sel).map_err(|why| format!("`{}`: {}", e, why))?;
        if !methods.contains(&sel) || listed.iter().any(|(s, _)| *s == sel) {
            return Err(diag!(
                "`{}`: `{}` is not a method of the class, or is listed twice",
                e,
                sel
            ));
        }
        Ok(sel)
    };
    let mut mo = MultiOut {
        unconnected: None,
        vunconnected: None,
        args: None,
        methods: Vec::new(),
        arg_values: Vec::new(),
        values: Vec::new(),
        flag_atoms: Vec::new(),
    };
    for (i, e) in v.split_whitespace().enumerate() {
        let Some((lhs, n)) = e.rsplit_once('=') else {
            return Err(diag!("`{}` is not {}", e, forms));
        };
        if lhs == "unconnected" {
            let k = count(e, n)?;
            if i != 0 || inlets.get(k) != Some(&Let::Signal) {
                return Err(diag!(
                    "`{}`: want it first, naming a signal inlet of the class",
                    e
                ));
            }
            mo.unconnected = Some(k);
        } else if lhs == "vunconnected" {
            let k = count(e, n)?;
            if i != usize::from(mo.unconnected.is_some()) || inlets.get(k) != Some(&Let::Signal) {
                return Err(diag!(
                    "`{}`: want it first or after `unconnected`, naming a signal inlet of the class",
                    e
                ));
            }
            mo.vunconnected = Some(k);
        } else if lhs == "args" {
            if mo.args.is_some() {
                return Err(diag!("`{}`: `args` given twice", e));
            }
            mo.args = Some(count(e, n)?);
        } else if let Some(sel) = lhs.strip_prefix("m:") {
            let sel = method(e, sel, &mo.methods)?;
            mo.methods.push((sel, count(e, n)?));
        } else if let Some(sel) = lhs.strip_prefix("v:") {
            let sel = method(e, sel, &mo.values)?;
            mo.values.push((sel, count(e, n)?));
        } else if let Some(flag) = lhs.strip_prefix("f:") {
            if !flag.starts_with('-')
                || flag.len() < 2
                || mo.flag_atoms.iter().any(|(f, _)| f == flag)
            {
                return Err(diag!(
                    "`{}`: `{}` is not a flag `-<word>`, or is listed twice",
                    e,
                    flag
                ));
            }
            mo.flag_atoms.push((flag.to_string(), count(e, n)?));
        } else if let Some(k) = lhs
            .strip_prefix("arg")
            .filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
        {
            let k = count(e, k)?;
            if mo.arg_values.iter().any(|(a, _)| *a == k) {
                return Err(diag!("`{}`: `arg{}` given twice", e, k));
            }
            mo.arg_values.push((k, count(e, n)?));
        } else {
            return Err(diag!("`{}` is not {}", e, forms));
        }
    }
    if mo.args.is_none()
        && mo.methods.is_empty()
        && mo.arg_values.is_empty()
        && mo.values.is_empty()
        && mo.flag_atoms.is_empty()
    {
        return Err(
            "no `args=<n>`, `arg<i>=<n>`, `m:<selector>=<n>` or `v:<selector>=<n>` entry".into(),
        );
    }
    Ok(mo)
}

/// One let token of an `inlets` / `outlets` line, or of a `variadic table` row (`row`): `s`, an inlet's `c` or
/// `c:<selector>`, an outlet's `c:<type>`. A `list` outlet names the length of the list it sends (`list2`): the queue builds
/// an arm of that many floats, so a token with no length, a bad one or one past the runtime's outlet hook is refused, but
/// in a row, where `c:list` is a list outlet the generator did not measure (the row is never lowered unless its lets are
/// the class's own lines).
fn parse_let(t: &str, outlet: bool, row: bool) -> Result<Let, Diag> {
    match (t, t.split_once(':')) {
        ("s", _) => Ok(Let::Signal),
        ("c", _) if !outlet => Ok(Let::Control(None)),
        (_, Some(("c", sel))) if !sel.is_empty() && !sel.contains(':') => {
            let sel = unescape_selector(sel)?;
            if outlet
                && sel.starts_with("list")
                && list_length(&sel).is_none()
                && !(row && sel == "list")
            {
                return Err(diag!(
                    "malformed list outlet `{}` (expected `c:list<N>`, N the atoms of every list it sends, 1 to {})",
                    t, LIST_OUTLET_MAX
                ));
            }
            Ok(Let::Control(Some(sel)))
        }
        _ => Err(diag!(
            "malformed let `{}` (expected `s`, {})",
            t,
            if outlet {
                "or `c:<type>`"
            } else {
                "`c` or `c:<selector>`"
            }
        )),
    }
}

/// The creation atoms a constructor of the types `creation` is handed: every atom for an `A_GIMME` constructor, else those
/// up to the last type (Pd drops the rest).
fn handed<'a, T>(creation: &[CreationType], args: &'a [T]) -> &'a [T] {
    let n = if creation == [CreationType::Gimme] {
        args.len()
    } else {
        args.len().min(creation.len())
    };
    &args[..n]
}

/// The ranges of a `letvalues` entry in words, as a refusal names them (`below 1 or from 2 to below 3`).
fn ranges_words(ranges: &[LetRange]) -> String {
    let v: Vec<String> = ranges.iter().map(LetRange::words).collect();
    match v.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {}", rest.join(", "), last),
        _ => v.join(""),
    }
}

/// `arg0=<3 arg1=<2`: the `letvalues` line as the descriptor writes it.
fn letvalues_text(lv: &[LetValues]) -> String {
    let e: Vec<String> = lv
        .iter()
        .map(|l| {
            let v: Vec<String> = l.ranges.iter().map(LetRange::text).collect();
            format!("arg{}={}", l.arg, v.join(","))
        })
        .collect();
    e.join(" ")
}

/// A finite number of a `letvalues` range.
fn let_bound(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|x| x.is_finite())
}

/// One range of a `letvalues` entry (`LetRange`), or `None` when `s` is not one or is empty (`2..<2`, `3..<=2`).
fn parse_let_range(s: &str) -> Option<LetRange> {
    let upper = |h: &str| match h.strip_prefix("<=") {
        Some(b) => let_bound(b).map(|b| (b, true)),
        None => h.strip_prefix('<').and_then(let_bound).map(|b| (b, false)),
    };
    let r = if let Some((l, h)) = s.split_once("..") {
        let lo = match l.strip_suffix('<') {
            Some(a) => (let_bound(a)?, false),
            None => (let_bound(l)?, true),
        };
        LetRange {
            lo: Some(lo),
            hi: upper(h)?,
        }
    } else if s.starts_with('<') {
        LetRange {
            lo: None,
            hi: upper(s)?,
        }
    } else {
        let v = let_bound(s)?;
        LetRange {
            lo: Some((v, true)),
            hi: (v, true),
        }
    };
    let (b, hc) = r.hi;
    match r.lo {
        Some((a, lc)) if a > b || (a == b && !(lc && hc)) => None,
        _ => Some(r),
    }
}

/// Parse the `letvalues` value: `arg<i>=<range>[,<range>...]` entries, ascending by `i`, each a creation atom the
/// constructor is handed as a float (any of an `A_GIMME` constructor's, else an `A_FLOAT` / `A_DEFFLOAT` type's) and
/// one or more non-empty ranges of finite bounds ([`LetRange`]), ascending and disjoint.
fn parse_letvalues(v: &str, creation: &[CreationType]) -> Result<Vec<LetValues>, Diag> {
    let mut out: Vec<LetValues> = Vec::new();
    for e in v.split_whitespace() {
        let bad = || format!("`{}` is not `arg<i>=<range>[,<range>...]`", e);
        let (lhs, vals) = e.split_once('=').ok_or_else(bad)?;
        let arg = lhs
            .strip_prefix("arg")
            .filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|k| k.parse::<usize>().ok())
            .ok_or_else(bad)?;
        if out.last().is_some_and(|l| l.arg >= arg) {
            return Err(diag!(
                "`{}`: the entries are not ascending by argument, or one is listed twice",
                e
            ));
        }
        if creation != [CreationType::Gimme] && !creation.get(arg).is_some_and(|t| t.is_float()) {
            return Err(diag!(
                "`{}`: creation argument {} is not a float the constructor is handed",
                e,
                arg
            ));
        }
        let mut ranges: Vec<LetRange> = Vec::new();
        for x in vals.split(',') {
            let r = parse_let_range(x).ok_or_else(|| {
                format!(
                    "`{}`: `{}` is not a value or a non-empty range (`<b`, `<=b`, `a..<b`, `a..<=b`, `a<..<b`, \
                     `a<..<=b`) of finite numbers",
                    e, x
                )
            })?;
            let after = |p: &LetRange| match r.lo {
                None => false,
                Some((a, lc)) => p.hi.0 < a || (p.hi.0 == a && !(p.hi.1 && lc)),
            };
            if ranges.last().is_some_and(|p| !after(p)) {
                return Err(diag!(
                    "`{}`: the range `{}` is not above the one before it",
                    e,
                    x
                ));
            }
            ranges.push(r);
        }
        out.push(LetValues { arg, ranges });
    }
    if out.is_empty() {
        return Err("no `arg<i>=<range>[,<range>...]` entry".into());
    }
    Ok(out)
}

/// `in c c out c:list2`: lets as a `variadic table` row writes them (a selector unescaped).
fn lets_text(inlets: &[Let], outlets: &[Let]) -> String {
    let tok = |l: &Let| match l {
        Let::Signal => "s".to_string(),
        Let::Control(None) => "c".to_string(),
        Let::Control(Some(sel)) => format!("c:{}", sel),
    };
    let mut s = "in".to_string();
    for l in inlets {
        s.push(' ');
        s.push_str(&tok(l));
    }
    s.push_str(" out");
    for l in outlets {
        s.push(' ');
        s.push_str(&tok(l));
    }
    s
}

/// Parse a `variadic table` value: rows `[<atoms>] in <inlet tokens> out <outlet tokens>` joined by ` ; `, the atoms of
/// one probed creation-argument vector (`[-]` for none; a number is a float, `*` an atom of either kind, any other atom a
/// symbol). The first row is the shape the `inlets` / `outlets` lines hold, and no two rows are matched by the same
/// arguments ([`ExtClass::table_row`]): each row is one shape of the class. The parts a row has after its lets are left to
/// [`parse_table_parts`].
fn parse_table(
    v: &str,
    creation: &[CreationType],
    inlets: &[Let],
    outlets: &[Let],
) -> Result<Vec<ShapeRow>, Diag> {
    let mut rows: Vec<ShapeRow> = Vec::new();
    for text in v.split(" ; ").map(str::trim) {
        let malformed = || {
            diag!(
                "malformed table row `{}` (expected `[<atoms>] in <inlet tokens> out <outlet tokens>`, `[-]` for no atom)",
                text
            )
        };
        let rest = text.strip_prefix('[').ok_or_else(malformed)?;
        let (atoms, rest) = rest.split_once(']').ok_or_else(malformed)?;
        let args: Vec<RowAtom> = match atoms.trim() {
            "-" => Vec::new(),
            "" => return Err(malformed()),
            a => a
                .split_whitespace()
                .map(|t| match t.parse::<f64>() {
                    Ok(x) if x.is_finite() => RowAtom::Float,
                    _ if t == "*" => RowAtom::Any,
                    _ => RowAtom::Symbol,
                })
                .collect(),
        };
        let mut toks: Vec<&str> = rest.split_whitespace().collect();
        toks.truncate(row_lets_end(&toks));
        if toks.first() != Some(&"in") {
            return Err(malformed());
        }
        let out = toks
            .iter()
            .position(|t| *t == "out")
            .ok_or_else(malformed)?;
        let row_lets = |ts: &[&str], outlet: bool| -> Result<Vec<Let>, Diag> {
            ts.iter()
                .map(|t| parse_let(t, outlet, true).map_err(|e| diag!("row `{}`: {}", text, e)))
                .collect()
        };
        let row = ShapeRow {
            args,
            inlets: row_lets(&toks[1..out], false)?,
            outlets: row_lets(&toks[out + 1..], true)?,
            lets: None,
        };
        rows.push(row);
    }
    let first = &rows[0];
    if first.inlets != inlets || first.outlets != outlets {
        return Err(diag!(
            "the first row's lets (`{}`) are not the `inlets` / `outlets` lines (`{}`)",
            lets_text(&first.inlets, &first.outlets),
            lets_text(inlets, outlets)
        ));
    }
    for (i, r) in rows.iter().enumerate() {
        let atoms = handed(creation, &r.args);
        if rows[..i].iter().any(|p| {
            let p = handed(creation, &p.args);
            p.len() == atoms.len() && p.iter().zip(atoms).all(|(a, b)| a.meets(*b))
        }) {
            return Err(diag!(
                "two rows take {} creation argument(s) of the same kinds: an instance would match both",
                atoms.len()
            ));
        }
    }
    Ok(rows)
}

/// Read the parts the rows of the `variadic table` value `v` have after their lets into the rows of `cls`
/// ([`ShapeRow::lets`]), every line they are read with parsed. Refused, naming the row: parts on a row of the
/// `inlets` / `outlets` lines' lets (the class's lines give them), on a class with a `letvalues` or `words` line or a
/// rule of its own over its creation atoms (which give a box's lets too), and what [`parse_row_lets`] refuses.
fn parse_table_parts(v: &str, cls: &mut ExtClass) -> Result<(), Diag> {
    for (i, text) in v.split(" ; ").map(str::trim).enumerate() {
        let toks: Vec<&str> = text
            .split_once(']')
            .map_or("", |(_, r)| r)
            .split_whitespace()
            .collect();
        if row_lets_end(&toks) == toks.len() {
            continue;
        }
        let row = |why: String| diag!("row `{}`: {}", text, why);
        let other = if !cls.letvalues.is_empty() {
            Some("a `letvalues` line")
        } else if !cls.words.is_empty() {
            Some("a `words` line")
        } else if cls.creation_rule().is_some() {
            Some("a rule of its own over its creation atoms")
        } else {
            None
        };
        if let Some(o) = other {
            return Err(row(format!(
                "the class has {}, which gives its lets too",
                o
            )));
        }
        let malformed = || {
            row("not `[<atoms>] in <inlet tokens> out <outlet tokens> heap <bytes>`, then `scalars`, `proxies`, \
                 `sends` and `outshapes` entries"
                .to_string())
        };
        let lets = parse_row_lets(&toks, cls, &row, &malformed)?;
        if lets.inlets == cls.inlets && lets.outlets == cls.outlets {
            return Err(row(
                "its lets are the `inlets` / `outlets` lines', whose heap is the class's"
                    .to_string(),
            ));
        }
        cls.table[i].lets = Some(lets);
    }
    Ok(())
}

/// The table, parsed once. A committed descriptor that does not validate is a defect of the tree, which the unit tests
/// of this module catch.
fn table() -> &'static [ExtClass] {
    static TABLE: OnceLock<Vec<ExtClass>> = OnceLock::new();
    TABLE.get_or_init(|| {
        DESCRIPTORS
            .iter()
            .map(|t| parse_descriptor(t).unwrap_or_else(|e| panic!("externals/descriptors: {}", e)))
            .collect()
    })
}

/// Every descriptor ever loaded from an `--ext-path` directory, once: a load of a descriptor equal to one here takes
/// this entry. An entry is never removed, so the `&'static` a lookup returned stays valid, and compiling the same
/// descriptors again takes no more memory.
static INTERNED: std::sync::Mutex<Vec<&'static ExtClass>> = std::sync::Mutex::new(Vec::new());

/// The descriptors loaded on threads that have started no compile ([`start_ext_registry`]), newest first: a direct
/// [`ExtClass::load_ext_path`] call (a unit test, a library user lowering by hand) registers its classes here, for the
/// lookups of every such thread.
static UNSCOPED: std::sync::RwLock<Vec<&'static ExtClass>> = std::sync::RwLock::new(Vec::new());

thread_local! {
    /// The descriptors the compile on this thread loaded, newest first, since it started ([`start_ext_registry`]);
    /// `None` on a thread that has started no compile, whose lookups read [`UNSCOPED`]. The thread's, not the
    /// process's: two compiles of one process, one after the other or at once, each see only their own loads.
    static SCOPED: std::cell::RefCell<Option<Vec<&'static ExtClass>>> = const { std::cell::RefCell::new(None) };
}

/// Run `f` on the loaded descriptors this thread's lookups see: its compile's, or the unscoped ones.
fn with_loaded<R>(f: impl FnOnce(&[&'static ExtClass]) -> R) -> R {
    SCOPED.with(|s| match &*s.borrow() {
        Some(v) => f(v),
        None => f(&UNSCOPED.read().unwrap_or_else(|p| p.into_inner())),
    })
}

/// Start a compile's registry of loaded descriptors on this thread, empty: until the next start, its lookups
/// ([`ext_class`], [`ext_class_names`]) see the built-in descriptors and those [`ExtClass::load_ext_path`] loads on
/// this thread since, not another compile's. The record of the classes a load found
/// (`cyclone_classes::set_ext_path_classes`) starts empty too. A compile calls it before its load, with or without an
/// `--ext-path`; the registry stays the thread's after the compile, for what the driver writes from it (the header).
pub fn start_ext_registry() {
    SCOPED.with(|s| *s.borrow_mut() = Some(Vec::new()));
    crate::cyclone_classes::set_ext_path_classes(Vec::new());
}

/// This thread's registry ([`start_ext_registry`]), for [`with_ext_registry`] on another thread of the same compile.
pub(crate) fn ext_registry() -> Option<Vec<&'static ExtClass>> {
    SCOPED.with(|s| s.borrow().clone())
}

/// Run `f` with `reg` ([`ext_registry`]) as this thread's registry, then restore the previous one (on a panic too):
/// the control plan's thread (`ControlPlan::build`) sees its compile's classes.
pub(crate) fn with_ext_registry<R>(
    reg: Option<Vec<&'static ExtClass>>,
    f: impl FnOnce() -> R,
) -> R {
    struct Restore(Option<Vec<&'static ExtClass>>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED.with(|s| *s.borrow_mut() = self.0.take());
        }
    }
    let _restore = Restore(SCOPED.with(|s| s.replace(reg)));
    f()
}

/// Register `cls` for this thread's lookups (its compile's registry, or the unscoped one), newest first, unless an
/// equal descriptor is registered there already.
fn register(cls: ExtClass) {
    let c: &'static ExtClass = {
        let mut pool = INTERNED.lock().unwrap_or_else(|p| p.into_inner());
        match pool.iter().find(|c| ***c == cls) {
            Some(c) => c,
            None => {
                let c: &'static ExtClass = Box::leak(Box::new(cls));
                pool.push(c);
                c
            }
        }
    };
    let add = |reg: &mut Vec<&'static ExtClass>| {
        if !reg.iter().any(|r| std::ptr::eq(*r, c)) {
            reg.insert(0, c);
        }
    };
    SCOPED.with(|s| match &mut *s.borrow_mut() {
        Some(v) => add(v),
        None => add(&mut UNSCOPED.write().unwrap_or_else(|p| p.into_inner())),
    });
}

/// The descriptor of the external class `name`, if pdlang knows one: a loaded descriptor first (this thread's
/// compile's, [`start_ext_registry`]), then the built-in one; then, for a name no class has, the class one of whose
/// `aliases` it is, looked up in the same order (`fiddle`: `fiddle~`, made by its creator as in Pd).
pub fn ext_class(name: &str) -> Option<&'static ExtClass> {
    if let Some(c) = with_loaded(|l| l.iter().find(|c| c.name == name).copied()) {
        return Some(c);
    }
    if let Some(c) = table().iter().find(|c| c.name == name) {
        return Some(c);
    }
    let aliased = |c: &&ExtClass| c.aliases.iter().any(|a| a == name);
    if let Some(c) = with_loaded(|l| l.iter().find(|c| aliased(c)).copied()) {
        return Some(c);
    }
    table().iter().find(aliased)
}

/// The names of the external classes: the built-in ones in table order, then each loaded class (this thread's
/// compile's) that is not built in, then each of their aliases no class is named (each a box name [`ext_class`]
/// finds).
pub fn ext_class_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = table().iter().map(|c| c.name.as_str()).collect();
    with_loaded(|l| {
        for c in l.iter().rev() {
            if !names.contains(&c.name.as_str()) {
                names.push(c.name.as_str());
            }
        }
    });
    let aliases: Vec<&'static str> = names
        .iter()
        .filter_map(|n| ext_class(n))
        .flat_map(|c| c.aliases.iter().map(String::as_str))
        .collect();
    for a in aliases {
        if !names.contains(&a) {
            names.push(a);
        }
    }
    names
}

/// How the lowering builds a class, derived from its descriptor's lets (docs/DESIGN-externals.md, "The descriptor
/// path"): a class with a signal let is a unit the runtime runs each tick; one with no signal let is a control class the
/// run-time queue calls; a unit with no signal outlet is also a call target of the queue (mixed) when it has a clock or
/// a message outlet (`avg~`, `peakamp~`), since what it sends then reaches the patch only as messages. A unit whose
/// outlets are all signals stays a plain unit with a clock too (`ffdelay~`): the clock is taken after each call and
/// fired from the queue either way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtKind {
    /// Signal lets only through the runtime's `perform` (`bob~`, `loop~`).
    Unit,
    /// Control lets only, every message a [`super::QStmt::ExtCall`] (`choice`).
    Control,
    /// A unit with no signal outlet whose outlets are messages (or which has a clock): a unit and a call target (`avg~`).
    Mixed,
}

impl ExtKind {
    /// The kind as a library manifest names it (`signal`, `control`, `mixed`).
    fn word(self) -> &'static str {
        match self {
            ExtKind::Unit => "signal",
            ExtKind::Control => "control",
            ExtKind::Mixed => "mixed",
        }
    }
}

/// The kind a class of these lets and `clocks` clocks is built as ([`ExtClass::kind`]).
fn lets_kind(inlets: &[Let], outlets: &[Let], clocks: u32) -> ExtKind {
    let sig_in = ExtClass::signal_lets(inlets) > 0;
    let sig_out = ExtClass::signal_lets(outlets) > 0;
    if !sig_in && !sig_out {
        return ExtKind::Control;
    }
    let msg_out = outlets.iter().any(|l| *l != Let::Signal);
    // a clock of a class whose outlets are all signals sends nothing the patch reads: it is taken after the call and
    // fired from the queue whatever the kind, so such a class is a plain unit
    if !sig_out && (clocks > 0 || msg_out) {
        ExtKind::Mixed
    } else {
        ExtKind::Unit
    }
}

impl ExtClass {
    /// The library the class comes from: the first word of its descriptor's `library` value (`else`, `cyclone`).
    pub fn library_name(&self) -> &str {
        self.library.split_whitespace().next().unwrap_or("")
    }

    /// The clock number of an instance's perform target ([`super::QExtClock`] with this `clock`): the queue target whose
    /// call runs the unit's `perform` with the outlet hook, so that what a class that sends from `perform`
    /// (`emits_from_perform`) sends runs its downstream at once (docs/DESIGN-externals.md 2.7). Past every clock a
    /// descriptor may have; it is no clock of the runtime's.
    pub const PERFORM_CLOCK: u32 = 1 << 16;

    /// Does `perform` send out of a message outlet of the class, so that the lowering runs its `perform` with the outlet
    /// hook when one is connected (a unit with a message outlet whose descriptor says `emits_from_perform yes`)?
    pub fn sends_from_perform(&self) -> bool {
        self.emits_from_perform && self.outlets.iter().any(|l| *l != Let::Signal)
    }

    /// Does a clock of the class send out of a message outlet beside a signal outlet (a unit with a clock, a signal
    /// outlet and a message outlet: `ramp~`, whose clock bangs its message outlet, ELSE's `envgen~`)? Such a unit stays a
    /// plain unit: its clock targets' arms are its message outlets' downstream (ext_q.rs `ext_clock_targets`), and the
    /// queue calls the methods of its main inlet, its float method included (`lower/unit/ext.rs` `is_call_edge`).
    pub fn sends_from_clock(&self) -> bool {
        self.clocks > 0
            && Self::signal_lets(&self.outlets) > 0
            && self.outlets.iter().any(|l| *l != Let::Signal)
    }

    /// The kind the lowering builds the class as. A class that sends from `perform` or from a clock
    /// ([`ExtClass::sends_from_perform`], [`ExtClass::sends_from_clock`]) is the kind its lets make it.
    pub fn kind(&self) -> Result<ExtKind, Diag> {
        Ok(lets_kind(&self.inlets, &self.outlets, self.clocks))
    }

    /// Load the descriptor `<dir>/<class>.desc` of each class of `names` from the first of `dirs` that has one, and
    /// register it for every later lookup ([`ext_class`]) of this thread's compile ([`start_ext_registry`]; on a thread
    /// that started none, of every such thread). A dir has the descriptor only when one of its
    /// entries is named `<class>.desc` exactly, byte for byte ([`desc_in_listing`]): on a case-insensitive filesystem
    /// (macOS's default) opening `clip~.desc` would open cyclone's `Clip~.desc`, and vanilla's `clip~` box would load
    /// another class's descriptor. A dir that is not a directory or cannot be listed, a descriptor
    /// that cannot be read, fails validation, names another class or describes a class the lowering cannot build is an
    /// error naming the file. A name `cyclone/<class>` is searched for as `<class>`, unless `<class>` is a cyclone signal
    /// class pdlang lowers itself (`cyclone_classes::is_cyclone_signal_class`). Any other name `<lib>/<class>` (one
    /// separator, neither part empty) is searched for as `<class>` too, and its descriptor is taken only when its library
    /// ([`ExtClass::library_name`]) is `<lib>`, as Pd loads `<lib>/<class>` from the library's folder
    /// ([`lib_prefixed_class`]); a name with another separator, or one that starts with a dot, is not searched for.
    /// The bare names a descriptor was taken for by a bare box or by a `<lib>/` box of its library (not `cyclone/`) are
    /// this thread's record (`cyclone_classes::set_ext_path_classes`): such a box is the external, not a kernel. A
    /// descriptor equal to a built-in one is not registered: the class stays built in. The result is the warnings: one
    /// `ext-descriptor-override` per loaded class that replaces a built-in descriptor with another.
    pub fn load_ext_path(dirs: &[String], names: &[&str]) -> Result<Vec<super::Warning>, Diag> {
        crate::cyclone_classes::set_ext_path_classes(Vec::new());
        for d in dirs {
            if !std::path::Path::new(d).is_dir() {
                return Err(diag!(
                    "the --ext-path directory '{}' does not exist or is not a directory",
                    d
                )
                .code(Code::ExtDescriptor));
            }
        }
        let mut warnings = Vec::new();
        // each class searched for, once, with the spellings of the boxes that name it: `None` a bare box or a
        // `cyclone/` one, `Some(lib)` a `<lib>/` one
        let mut wanted: Vec<(&str, Vec<Option<&str>>)> = Vec::new();
        for &name in names {
            // `cyclone/<class>` is the box the desugar renames to `<class>` once the class is known
            // (`desugar::lib_prefixed_external`): its descriptor is `<class>`'s, but for a cyclone signal class
            // pdlang lowers itself, which keeps its kernel (the record of this load is still empty here)
            if name
                .strip_prefix("cyclone/")
                .is_some_and(crate::cyclone_classes::is_cyclone_signal_class)
            {
                continue;
            }
            let (class, lib) = match name.strip_prefix("cyclone/") {
                Some(c) => (c, None),
                None => match lib_prefixed_class(name) {
                    Some((lib, c)) => (c, Some(lib)),
                    None => (name, None),
                },
            };
            if class.is_empty() || class.starts_with('.') || class.contains(['/', '\\']) {
                continue;
            }
            match wanted.iter_mut().find(|(c, _)| *c == class) {
                Some((_, by)) => by.push(lib),
                None => wanted.push((class, vec![lib])),
            }
        }
        // the names a descriptor was taken for by a bare box or a `<lib>/` box of its library, each once
        let mut found: Vec<&str> = Vec::new();
        // each dir's entry names, read once, when the first name is searched for
        let mut listings: Option<Vec<Vec<std::ffi::OsString>>> = None;
        for (name, by) in wanted {
            if listings.is_none() {
                listings = Some(
                    dirs.iter()
                        .map(|d| dir_listing(d))
                        .collect::<Result<_, _>>()?,
                );
            }
            let Some(path) = dirs
                .iter()
                .zip(listings.iter().flatten())
                .filter(|(_, l)| desc_in_listing(l, name))
                .map(|(d, _)| std::path::Path::new(d).join(format!("{}.desc", name)))
                .find(|p| p.is_file())
            else {
                continue;
            };
            let shown = path.display();
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read the descriptor '{}': {}", shown, e))?;
            let cls = parse_descriptor(&text)
                .map_err(|e| super::coded_as(diag!("{}: {}", shown, e), &e))?;
            if cls.name != name {
                return Err(diag!(
                    "{}: descriptor of `{}`: key `class`: the file is named for the class `{}`",
                    shown,
                    cls.name,
                    name
                )
                .code(Code::ExtDescriptor));
            }
            // only `<lib>/` boxes of another library name the class: Pd would not find this file for them
            let lib = cls.library_name();
            if by.iter().all(|b| b.is_some_and(|l| l != lib)) {
                continue;
            }
            let bare = names.contains(&name);
            if bare || by.contains(&Some(lib)) {
                found.push(name);
            }
            cls.kind().map_err(|e| format!("{}: {}", shown, e))?;
            // the built-in descriptor itself (a directory holding a copy of `externals/descriptors/`): the class stays
            // the built-in one, with no warning
            if table().contains(&cls) {
                continue;
            }
            if table().iter().any(|c| c.name == name) {
                warnings.push(super::Warning::new(
                    super::warn::EXT_DESCRIPTOR_OVERRIDE,
                    None,
                    format!(
                        "the descriptor '{}' replaces the built-in descriptor of the class '{}' \
                         (externals/descriptors/{}.desc)",
                        shown, name, name
                    ),
                ));
            }
            register(cls);
        }
        // a box written bare, or `<lib>/<class>` of the class's library, is the external even where pdlang has a kernel
        // of the name; `cyclone/<class>` is not
        crate::cyclone_classes::set_ext_path_classes(
            found.into_iter().map(str::to_string).collect(),
        );
        Ok(warnings)
    }

    /// Is this one of the built-in descriptors (`externals/descriptors/`, built by `externals/build.sh`), not one
    /// loaded from `--ext-path`?
    pub fn is_built_in(&self) -> bool {
        table().iter().any(|c| std::ptr::eq(c, self))
    }

    /// Does the lowering build the class as a unit ([`ExtKind::Unit`] or [`ExtKind::Mixed`])?
    pub fn is_unit(&self) -> bool {
        matches!(self.kind(), Ok(ExtKind::Unit | ExtKind::Mixed))
    }

    /// Is the class a control class the queue calls ([`ExtKind::Control`])?
    pub fn is_control(&self) -> bool {
        self.kind() == Ok(ExtKind::Control)
    }

    /// Is the class a unit the queue also calls ([`ExtKind::Mixed`])?
    pub fn is_mixed(&self) -> bool {
        self.kind() == Ok(ExtKind::Mixed)
    }

    /// The entries of the runtime's method table of the class (`struct _class` `meth`, `externals/extrt/extrt.c`): every
    /// `class_addmethod` but those of the four selectors the runtime files in a fixed slot (`bang`, `float`, `symbol`,
    /// `list`). The descriptor lists a slot method without its argument types, so a method is a table entry when it is
    /// not one of the five slot names, as the method index of a call counts it. A proxy class's table is in the same
    /// table of the runtime: the larger of the class's and its proxy classes' counts.
    pub fn table_methods(&self) -> usize {
        let table = |ms: &[String]| ms.iter().filter(|m| !SLOTS.contains(&m.as_str())).count();
        self.proxies
            .iter()
            .map(|p| table(&p.methods))
            .fold(table(&self.methods), usize::max)
    }

    /// The heap of one box of the class with the creation atoms `args`, in bytes: `heap_ctor` for those atoms plus
    /// `heap_msg`, its share of the ctx's one heap (`externals/extrt/extrt.c`) when it gets no message. An error when
    /// the heap rule cannot be evaluated for the atoms. A `flags` rule of a duration is read at [`MsgHeap::SR`]; see
    /// [`ExtClass::instance_heap_at`].
    pub fn instance_heap(&self, args: &[Arg]) -> Result<u64, Diag> {
        self.instance_heap_at(args, MsgHeap::SR)
    }

    /// [`ExtClass::instance_heap`] with the `flags` rules evaluated at the sample rate `max_sr`
    /// ([`ExtClass::ctor_heap`]).
    pub fn instance_heap_at(&self, args: &[Arg], max_sr: u32) -> Result<u64, Diag> {
        Ok(self.ctor_heap(args, max_sr)? + u64::from(self.heap_msg))
    }

    /// The heap of one box of the class with the creation atoms `args` whose methods get the constant
    /// messages `calls` (docs/DESIGN-externals.md 1.1b, O1): the larger of [`ExtClass::ctor_heap`] for `args` and every `peak` rule
    /// of the `msgheap` line over a call of its method, plus every `each` rule once for each call that runs once
    /// ([`MsgCall::once`]), plus `heap_msg`. A call of a method with no rule, or one its rule reads no size from
    /// ([`MsgHeap::eval`]), adds nothing; with no call this is [`ExtClass::instance_heap`]. `max_sr` is the rate an `sr`
    /// rule is evaluated at. An error when `heap_ctor` cannot be evaluated for `args` or a rule's size passes 32 bits.
    pub fn box_heap(&self, args: &[Arg], calls: &[MsgCall], max_sr: u32) -> Result<u64, Diag> {
        let mut peak = self.ctor_heap(args, max_sr)?;
        let mut each = 0u64;
        for c in calls {
            let Some(m) = self.msgheap.iter().find(|m| m.selector == c.selector) else {
                continue;
            };
            let v = m.eval(c.atoms, max_sr).map_err(|e| {
                let atoms: Vec<String> = c.atoms.iter().map(|a| a.to_string()).collect();
                diag!(
                    "`{}`: the heap rule `msgheap` of `{}` cannot be evaluated for `{} {}`: {}",
                    self.name,
                    m.selector,
                    m.selector,
                    atoms.join(" "),
                    e
                )
            })?;
            match (v, m.kind) {
                (Some(v), MsgHeapKind::Peak) => peak = peak.max(v),
                (Some(v), MsgHeapKind::Each) if c.once => each += v,
                _ => {}
            }
        }
        Ok(peak + each + u64::from(self.heap_msg))
    }

    /// The targets of [`ExtClass::extrt_counts`] and `ExtrtCounts::block_bytes`, by the name a caller outside this
    /// module uses.
    pub const EXTRT_NATIVE: ExtrtTarget = ExtrtTarget::Native;
    pub const EXTRT_WASM32: ExtrtTarget = ExtrtTarget::Wasm32;
    pub const EXTRT_THUMBV7EM: ExtrtTarget = ExtrtTarget::Thumbv7em;

    /// The runtime's counts (`struct pdlang_ext_counts`, `externals/extrt/extrt.c`) of the externals block of one
    /// patch whose external boxes are `boxes`, each its class and its float creation arguments, built for `target`.
    /// The first eight are computed from the descriptors (docs/DESIGN-externals.md 1.1a):
    ///
    /// - `heap_bytes`: the least of the ctx's one heap the boxes need, each box's [`ExtClass::instance_heap`] rounded up
    ///   to the heap's 16-byte unit, added (0 when no box allocates); the heap is not a table of the block, but memory
    ///   the start is given beside it;
    /// - `obj_bytes`: each box's `size` rounded up to 16, as `pd_new` takes it from the object pool, added;
    /// - `classes`, `inst`: the patch's classes (one `class_new` per setup, and one per proxy class it makes) and boxes;
    /// - `lets`: the larger of each box's [`ExtClass::inlet_records`] and of its outlets ([`ExtClass::box_outlets`]),
    ///   each added;
    /// - `methods`: the most [`ExtClass::table_methods`] of one class; `sig`: the most signal lets of one box;
    /// - `clocks`: the boxes' `clocks` added.
    ///
    /// Each table but the heap is at least 1. The last three, the symbol table, its characters and the perform chain words of one
    /// instance, no descriptor bounds: they are the target's values (the `-DMAX_SYMS`, `-DSYM_CHARS`, `-DCHAIN_WORDS`
    /// of `externals/build.sh`'s arm case on thumbv7em, which `externals/ext_pool_check.sh` holds the classes to). A box
    /// whose heap rule cannot be evaluated for its arguments is an error, as the lowering refuses it. The counts of
    /// boxes whose messages grow their heaps are [`ExtClass::extrt_counts_with_heap`]'s.
    pub fn extrt_counts(
        boxes: &[(&ExtClass, &[f64])],
        target: ExtrtTarget,
    ) -> Result<ExtrtCounts, Diag> {
        let mut heap = 0u64;
        let args: Vec<Vec<Arg>> = boxes
            .iter()
            .map(|(_, a)| a.iter().map(|v| Arg::Num(*v)).collect())
            .collect();
        for ((cls, _), args) in boxes.iter().zip(&args) {
            heap += cls.instance_heap(args)?.div_ceil(16) * 16;
        }
        let with_args: Vec<(&ExtClass, &[Arg])> = boxes
            .iter()
            .zip(&args)
            .map(|((c, _), a)| (*c, a.as_slice()))
            .collect();
        Self::extrt_counts_with_heap(&with_args, heap, target)
    }

    /// [`ExtClass::extrt_counts`] of the boxes `boxes`, each its class and its creation atoms, that need `heap` bytes
    /// of the ctx's one heap (the patch's minimum, `pdlang_control::control::heap_minimum`): `heap_bytes` is `heap`;
    /// the atoms give a box's lets ([`ExtClass::box_lets`], [`ExtClass::box_outlets`]).
    pub fn extrt_counts_with_heap(
        boxes: &[(&ExtClass, &[Arg])],
        heap: u64,
        target: ExtrtTarget,
    ) -> Result<ExtrtCounts, Diag> {
        let round16 = |n: u64| n.div_ceil(16) * 16;
        let (mut obj, mut inlets, mut outlets, mut clocks) = (0u64, 0u64, 0u64, 0u64);
        let (mut methods, mut sig) = (0u64, 0u64);
        let mut classes: Vec<&str> = Vec::new();
        let mut proxy_classes = 0u64;
        for (cls, args) in boxes {
            let outs = cls.box_outlets(args);
            obj += round16(u64::from(cls.size));
            if !classes.contains(&cls.name.as_str()) {
                classes.push(cls.name.as_str());
                proxy_classes += cls.proxy_classes().len() as u64;
            }
            inlets += cls.inlet_records(args) as u64;
            outlets += outs.len() as u64;
            clocks += u64::from(cls.clocks);
            methods = methods.max(cls.table_methods() as u64);
            let ins = cls.box_lets(args).inlets;
            sig = sig.max((Self::signal_lets(ins) + Self::signal_lets(&outs)) as u64);
        }
        let (syms, sym_chars, chain_words) = match target {
            ExtrtTarget::Native | ExtrtTarget::Wasm32 => (256, 4096, 160),
            ExtrtTarget::Thumbv7em => (128, 1024, 24),
        };
        let n = ExtrtCounts {
            heap_bytes: heap,
            obj_bytes: obj.max(16),
            classes: (classes.len() as u64 + proxy_classes).max(1),
            methods: methods.max(1),
            inst: (boxes.len() as u64).max(1),
            lets: inlets.max(outlets).max(1),
            sig: sig.max(1),
            clocks: clocks.max(1),
            syms,
            sym_chars,
            chain_words,
        };
        if n.values().iter().any(|&v| v > u64::from(u32::MAX)) {
            return Err(diag!(
                "the externals runtime's counts {:?} pass its `unsigned` fields",
                n.values()
            ));
        }
        Ok(n)
    }
}

/// The prefix of every refusal of a table a `tables` class names (the `tables` line, [`ExtClass::patch_tables`]).
pub(crate) const PD_EXT_TABLE_REFUSAL: &str =
    "pdlang builds a C external that reads a Pd table only over a table of the patch it names at creation that nothing writes";

/// ELSE's `BUFFER_MAXCHANS` (`src/shared/buffer.h`): the channel a `tables` class clamps its channel number to.
const BUFFER_MAXCHANS: i64 = 4096;

/// A table the external boxes of a patch read ([`ExtClass::patch_tables`]).
#[derive(Clone, Debug, PartialEq)]
pub struct ExtTable {
    /// The table's name, the loader's realisation.
    pub name: String,
    /// Its saved points, the rest of its size 0.
    pub points: Vec<f32>,
    /// The place in the boxes' order of the box before whose constructor the module registers the table; the number
    /// of boxes for after the last constructor (every reader is made before the table in Pd).
    pub before: usize,
}

/// A box reading a table, for [`ExtClass::patch_tables`]: its node, its place in Pd's creation order and, per name it
/// looks up that a table of the patch has, that table's place (`None`: not known, [`CreationOrder`]).
struct ReaderPlaces {
    node: NodeId,
    place: Option<usize>,
    named: Vec<(String, Option<usize>)>,
}

/// Pd's creation order of a patch's boxes and tables: the order of their records in the file, an abstraction's
/// where its box stands (the loader inlines it there). Pd makes a box, and the table of a `table` box, when it reads
/// its record (`canvas_obj`, src/g_text.c), and binds an `#X array`'s name when it reads that record
/// (`graph_array`, src/g_array.c). Of a box and a table, the one with the smaller place is made first. A box of
/// record serial `s` (the one the flattening keeps in [`Patch::nesting`](crate::pdparse::Patch::nesting); a flat
/// patch: its index) has the place `2 s + 1`; an array the place `2 n`, `n` its
/// [`ArrayDecl::serial`](crate::pdparse::ArrayDecl::serial), the number of box records before its record: it comes
/// after every box before it in the file and before every box after it, whatever canvas holds it (an array of a
/// graph holding several, a graph beside an empty sub-patch, a graph in a sub-patch or an abstraction instance).
struct CreationOrder<'a> {
    p: &'a super::Patch,
}

impl<'a> CreationOrder<'a> {
    fn of(p: &'a super::Patch) -> CreationOrder<'a> {
        CreationOrder { p }
    }

    /// The place of the box `node`; `None` for a box the flattening kept no record serial of.
    fn node(&self, node: NodeId) -> Option<usize> {
        let serial = if self.p.nesting.is_empty() {
            node.index()
        } else {
            self.p.nesting.get(&node)?.1
        };
        Some(2 * serial + 1)
    }

    /// The place of the table `name`: its `#X array` or its `table` box.
    fn table(&self, name: &str) -> Option<usize> {
        if let Some(a) = self
            .p
            .arrays
            .iter()
            .find(|a| a.name.split(' ').next() == Some(name))
        {
            return Some(2 * a.serial);
        }
        let n = self.p.nodes.iter().find(|n| {
            n.kind == crate::pdparse::NodeKind::Object
                && n.name == "table"
                && matches!(n.args.first(), Some(Arg::Sym(s)) if s == name)
        })?;
        self.node(n.index)
    }
}

impl ExtClass {
    /// Whether a message of `selector` into the first inlet of a `tables` class names its table at run time: a method
    /// of one symbol argument (`set(s)`, `wavetable~`'s `table(s)`: `buffer_setarray`), and `channel` for a class of the
    /// line's `ch` (another `<k-1>-<name>`).
    pub fn renames_table(&self, selector: &str) -> bool {
        self.tables
            && (self.symbol_methods.iter().any(|m| m == selector)
                || (self.table_channel && selector == "channel"))
    }

    /// The table names an instance of a `tables` class made with `args` looks up, in the order ELSE's `buffer.c` does
    /// (`buffer_init`, then `buffer_getchannel` from the constructor, again from `dsp` and from each lookup of
    /// `tabreader`'s float): the first symbol atom that is not a flag (`-<word>`) is the name `n`. A class of the
    /// line's `ch` ([`ExtClass::table_channel`]) takes `-ch <k>` before the name or a float after it as the channel `k`
    /// (truncated, clamped to 1 ..= `BUFFER_MAXCHANS`); every other class passes channel 0, which reads as channel 1.
    /// Channel 1 reads `n`, or `0-n` when there is no `n`, channel `k` reads `<k-1>-n`. `None` for a class without the
    /// line or an instance that names no table (no symbol atom: it reads none).
    pub fn table_names(&self, args: &[Arg]) -> Option<Vec<String>> {
        if !self.tables {
            return None;
        }
        let (mut name, mut ch, mut i) = (None::<&str>, 1i64, 0usize);
        while i < args.len() {
            match &args[i] {
                Arg::Sym(s) if self.table_channel && name.is_none() && s == "-ch" => {
                    if let Some(Arg::Num(v)) = args.get(i + 1) {
                        ch = *v as i64;
                    }
                    i += 1;
                }
                Arg::Sym(s) if name.is_none() && s.starts_with('-') => {}
                Arg::Sym(s) if name.is_none() => name = Some(s),
                Arg::Num(v) if self.table_channel && name.is_some() => ch = *v as i64,
                _ => {}
            }
            i += 1;
        }
        let n = name?;
        let k = ch.clamp(1, BUFFER_MAXCHANS);
        Some(if k == 1 {
            vec![n.to_string(), format!("0-{}", n)]
        } else {
            vec![format!("{}-{}", k - 1, n)]
        })
    }

    /// The tables the external boxes `boxes` of `p` read ([`ExtClass::table_names`]), each once, in the order the
    /// boxes first name them. A box's first name that a table of the patch has is the one it reads
    /// (`control::table_defs`: the `#X array` records and the `table` objects, their saved points, the rest 0). Refused
    /// naming the box: a name with a `$` the loader left; a box whose names no table has (Pd's constructor posts
    /// `no such array` and the instance reads nothing); a table something writes at run time (a control or signal
    /// writer naming it or a writer named at run time, a `send` or a message box addressing it, a `soundfiler`).
    ///
    /// Each table is registered right before the constructor of the first of its readers that Pd makes after it
    /// ([`ExtTable::before`]), so a reader Pd makes before its table misses it in its constructor as in Pd (ELSE's
    /// `buffer.c` posts `no such array` where it complains) and finds it at `dsp` or at a later lookup. Pd makes the
    /// boxes and tables in file order, a sub-patch's or an abstraction's where it stands ([`CreationOrder`]); the module
    /// makes the boxes in `boxes`' order. Refused naming the box: a box whose constructor would find another table
    /// than in Pd because the two orders differ, and a box or a `table` box whose place in the file is not known.
    pub fn patch_tables(p: &super::Patch, boxes: &[super::QExt]) -> Result<Vec<ExtTable>, Diag> {
        let mut out: Vec<ExtTable> = Vec::new();
        let mut defs: Option<Vec<super::TableDef>> = None;
        // per reading box: its place in `boxes`, its names and the table of `out` it reads
        let mut readers: Vec<(usize, Vec<String>, usize)> = Vec::new();
        for (i, e) in boxes.iter().enumerate() {
            let Some(names) = ext_class(&e.class).and_then(|c| c.table_names(&e.creation)) else {
                continue;
            };
            let n = p
                .node(e.node)
                .ok_or_else(|| diag!("an external box the patch does not hold (internal)"))?;
            let refuse =
                |why: String| super::cerr::<Diag>(n, &format!("{}: {}", PD_EXT_TABLE_REFUSAL, why));
            if let Some(s) = names.iter().find(|s| s.contains('$')) {
                return Err(refuse(format!(
                    "`{}` names the table `{}`, a dollar argument the loader could not realise",
                    n.name, s
                )));
            }
            if defs.is_none() {
                defs = Some(super::prims::table_defs(p)?);
            }
            let defs = defs.as_ref().expect("read above");
            let Some(t) = names
                .iter()
                .find_map(|s| defs.iter().find(|d| d.name == *s))
            else {
                return Err(refuse(format!(
                    "`{}` names {}, which no table of the patch is (an `#X array` or a `table`)",
                    n.name,
                    names
                        .iter()
                        .map(|s| format!("`{}`", s))
                        .collect::<Vec<_>>()
                        .join(" or ")
                )));
            };
            if let Some((w, why)) = table_writer(p, &t.name) {
                let wn = p.node(w).map_or("?", |w| w.name.as_str());
                return Err(refuse(format!(
                    "`{}` reads the table `{}`, which `{}` (node {}) writes at run time: {}",
                    n.name, t.name, wn, w, why
                )));
            }
            let k = match out.iter().position(|o| o.name == t.name) {
                Some(k) => k,
                None => {
                    let mut points = t.init.clone();
                    points.resize(t.len as usize, 0.0);
                    out.push(ExtTable {
                        name: t.name.clone(),
                        points,
                        before: boxes.len(),
                    });
                    out.len() - 1
                }
            };
            readers.push((i, names, k));
        }
        if readers.is_empty() {
            return Ok(out);
        }
        let order = CreationOrder::of(p);
        let defs = defs.as_ref().expect("read with the first reader");
        // the place in Pd's creation order of each table of the patch a reader names (None: not known)
        let table_key = |s: &str| -> Option<Option<usize>> {
            defs.iter().any(|d| d.name == s).then(|| order.table(s))
        };
        let keys: Vec<ReaderPlaces> = readers
            .iter()
            .map(|(i, names, _)| {
                let node = boxes[*i].node;
                ReaderPlaces {
                    node,
                    place: order.node(node),
                    named: names
                        .iter()
                        .filter_map(|s| table_key(s).map(|k| (s.clone(), k)))
                        .collect(),
                }
            })
            .collect();
        // a box (the reader or a `table` box) the flattening kept no record serial of
        let unshown = |node: NodeId, t: &str| {
            let n = p.node(node).map_or("?", |n| n.name.as_str());
            super::cerr::<Diag>(
                p.node(node).expect("a box of the patch"),
                &format!(
                    "{}: `{}` and the table `{}`: which of the two Pd makes first is not known (a box the \
                     flattening kept no place in the file of)",
                    PD_EXT_TABLE_REFUSAL, n, t
                ),
            )
        };
        for (
            (i, _, k),
            ReaderPlaces {
                node,
                place: bk,
                named,
            },
        ) in readers.iter().zip(&keys)
        {
            let Some(bk) = bk else {
                return Err(unshown(*node, &out[*k].name));
            };
            let tk = named
                .iter()
                .find(|(s, _)| *s == out[*k].name)
                .and_then(|(_, tk)| *tk)
                .ok_or_else(|| unshown(*node, &out[*k].name))?;
            if tk < *bk {
                out[*k].before = out[*k].before.min(*i);
            }
        }
        for (
            (i, _, _),
            ReaderPlaces {
                node,
                place: bk,
                named,
            },
        ) in readers.iter().zip(&keys)
        {
            let bk = bk.expect("checked above");
            // what Pd's constructor finds: the first name whose table Pd made before the box
            let mut pd_found = None;
            for (s, tk) in named {
                match tk {
                    None => return Err(unshown(*node, s)),
                    Some(tk) if *tk < bk => {
                        pd_found = Some(s.as_str());
                        break;
                    }
                    Some(_) => {}
                }
            }
            // what the module's constructor finds: the first name registered before it
            let found = named.iter().find_map(|(s, _)| {
                out.iter()
                    .find(|o| o.name == *s && o.before <= *i)
                    .map(|o| o.name.as_str())
            });
            if pd_found != found {
                let n = p.node(*node).expect("a box of the patch");
                return Err(super::cerr(
                    n,
                    &format!(
                        "{}: `{}` finds {} when Pd makes it but not when the module does, which makes the C \
                         external boxes in the patch's box order, a sub-patch's after its parent's",
                        PD_EXT_TABLE_REFUSAL,
                        n.name,
                        pd_found.map_or("no table".to_string(), |s| format!("the table `{}`", s))
                    ),
                ));
            }
        }
        Ok(out)
    }

    /// The tables the constant names of the method calls `calls` name (a `tables method` message's table atoms,
    /// [`ExtCallSite::syms`](super::ExtCallSite::syms)) that a table of `p` holds and `have` (the creation readers'
    /// tables, [`ExtClass::patch_tables`]) lacks, each once, in the order the calls first name them, registered after
    /// every constructor (`before` the number of boxes): a message runs after the load, which made every table. A name
    /// no table has is not registered (the class finds none and posts, as in Pd).
    pub fn call_tables(
        p: &super::Patch,
        calls: &[super::ExtCallSite],
        have: &[ExtTable],
        before: usize,
    ) -> Result<Vec<ExtTable>, Diag> {
        let mut out: Vec<ExtTable> = Vec::new();
        let names: Vec<&str> = calls
            .iter()
            .flat_map(|c| c.syms.iter().flatten())
            .map(String::as_str)
            .collect();
        if names.is_empty() {
            return Ok(out);
        }
        let defs = super::prims::table_defs(p)?;
        for s in names {
            if have.iter().chain(&out).any(|t| t.name == s) {
                continue;
            }
            if let Some(t) = defs.iter().find(|d| d.name == s) {
                let mut points = t.init.clone();
                points.resize(t.len as usize, 0.0);
                out.push(ExtTable {
                    name: t.name.clone(),
                    points,
                    before,
                });
            }
        }
        Ok(out)
    }

    /// The object pool bytes the runtime takes for tables of `points` points each (extrt.c `add_table`): a record
    /// (`struct _garray`, a pointer, a pointer, an int and a pointer, rounded up to 16) per table and, on a 64-bit host
    /// where a `t_word` is 8 bytes, a `t_word` copy of its points (rounded up to 16); on wasm32 and thumbv7em a `t_word`
    /// is a float and the record points at the module's cells.
    pub fn table_obj_bytes(points: &[usize], target: ExtrtTarget) -> u64 {
        let round16 = |n: u64| n.div_ceil(16) * 16;
        points
            .iter()
            .map(|&n| match target {
                ExtrtTarget::Native => round16(32) + round16(n as u64 * 8),
                ExtrtTarget::Wasm32 | ExtrtTarget::Thumbv7em => round16(16),
            })
            .sum()
    }
}

/// A box of `p` that writes the table `name` at run time, and how, for [`ExtClass::patch_tables`]: a control or
/// signal table writer (`tabwrite`, `tabwrite~`, `tabsend~`, an `array` but `array define`) naming it or naming its
/// table at run time (no symbol argument), any `soundfiler`, a `send` to it, or a message box that names it after a
/// `;`. A `set` that points a `tabwrite` or `tabwrite~` of another table at `name` makes it a writer too.
pub(crate) fn table_writer(p: &super::Patch, name: &str) -> Option<(NodeId, String)> {
    table_writer_but(p, name, &|_| false)
}

/// What fills a table that a message to a C external names ([`message_table`]).
#[derive(Debug, PartialEq)]
pub(crate) enum MessageTable {
    /// Nothing at run time: the table keeps its saved points.
    Saved,
    /// One `tabwrite~` that names only this table, no `set` re-targeting it.
    Live,
    /// A writer whose cells no lookup can follow, or a second one, and how it writes.
    Refused(NodeId, String),
}

/// How the table `name` is filled in `p` for a C external that looks it up when a message names it. A `tabwrite~` no
/// message reaches never records (Pd starts it stopped), so it is no writer here.
pub(crate) fn message_table(p: &super::Patch, name: &str) -> MessageTable {
    let idle = |n: &crate::pdparse::Node| n.name == "tabwrite~" && !super::q_tabw_target(p, n);
    let Some((w, why)) = table_writer_but(p, name, &idle) else {
        return MessageTable::Saved;
    };
    let live = p.node(w).filter(|n| {
        n.name == "tabwrite~" && matches!(n.args.as_slice(), [Arg::Sym(s)] if s == name)
    });
    let Some(live) = live else {
        return MessageTable::Refused(w, why);
    };
    if super::q_tabsel_target(p, live) {
        return MessageTable::Refused(w, "a `set` message re-targets it".into());
    }
    match table_writer_but(p, name, &|n| n.index == w || idle(n)) {
        None => MessageTable::Live,
        Some((w2, why)) => MessageTable::Refused(w2, format!("{}, a second writer", why)),
    }
}

/// [`table_writer`] over the boxes `skip` does not hold.
fn table_writer_but(
    p: &super::Patch,
    name: &str,
    skip: &dyn Fn(&crate::pdparse::Node) -> bool,
) -> Option<(NodeId, String)> {
    use crate::pdparse::NodeKind;
    let set_at = |n: &crate::pdparse::Node| {
        matches!(n.name.as_str(), "tabwrite" | "tabwrite~")
            && super::pd_tab_set_names_rt(p, n, &|_| true, false)
                .is_ok_and(|(v, _)| v.iter().any(|t| t == name))
    };
    let names =
        |n: &crate::pdparse::Node| n.args.iter().any(|a| matches!(a, Arg::Sym(s) if s == name));
    let no_name = |n: &crate::pdparse::Node| !n.args.iter().any(|a| matches!(a, Arg::Sym(_)));
    for n in p.nodes.iter().filter(|n| !skip(n)) {
        match n.kind {
            NodeKind::Object if n.name == "soundfiler" => {
                return Some((n.index, "`soundfiler` may load any table".into()))
            }
            NodeKind::Object
                if matches!(n.name.as_str(), "tabwrite" | "tabwrite~" | "tabsend~")
                    || (n.name == "array"
                        && !matches!(n.args.first(), Some(Arg::Sym(s)) if s == "define" || s == "d")) =>
            {
                if names(n) {
                    return Some((n.index, "it writes the table".into()));
                }
                if no_name(n) || (n.name == "array" && n.args.len() < 2) {
                    return Some((n.index, "it names its table at run time".into()));
                }
                if set_at(n) {
                    return Some((n.index, "a `set` message points it at the table".into()));
                }
            }
            NodeKind::Object
                if matches!(n.name.as_str(), "s" | "send")
                    && matches!(n.args.first(), Some(Arg::Sym(s)) if s == name) =>
            {
                return Some((n.index, "it sends messages to the table".into()))
            }
            NodeKind::Placeholder if n.name == "msg" => {
                let mut after_semi = false;
                for t in &n.body {
                    if after_semi && t.trim_end_matches(['\\', ',', ';']) == name {
                        return Some((n.index, "it sends messages to the table".into()));
                    }
                    after_semi = t.ends_with(';');
                }
            }
            _ => {}
        }
    }
    None
}

/// The refusal of a message into a box of a `tables` class that renames its table ([`ExtClass::renames_table`];
/// `class` as the box names it): the table it would read is named at run time.
pub(crate) fn table_message_refusal(class: &str, selector: &str) -> String {
    format!(
        "{}: a `{}` message into `{}` names its table at run time, which is not built",
        PD_EXT_TABLE_REFUSAL, selector, class
    )
}

/// The refusal of a message into control inlet `inlet` (past the first) of a box of a `tables` class: the method it
/// calls may look up another table at run time (cyclone's `index~` that of its channel).
pub(crate) fn table_inlet_refusal(class: &str, inlet: usize) -> String {
    format!(
        "{}: a message into inlet {} of `{}` may name its table at run time, which is not built",
        PD_EXT_TABLE_REFUSAL, inlet, class
    )
}

/// The outlets of a `fiddle~` box as a descriptor's `outlets` line writes them (Pd's `sigfiddle_new` and
/// `sigfiddle_doinit`, extra/fiddle~/fiddle~.c at f009fd8d): note, attack, one 2-atom list per pitch, envelope, and a
/// list of 3 atoms per peak when the fourth atom asks for peaks out. Each atom is truncated to an integer as the C
/// converts it; with both peak atoms 0 it analyses its default peaks and puts none out; the pitches are clipped to 0..3
/// and set to 1 when it analyses peaks and none was asked.
fn fiddle_outlets(args: &[Arg]) -> Vec<&'static str> {
    let at = |i: usize| match args.get(i) {
        Some(Arg::Num(v)) if v.is_finite() => v.trunc(),
        _ => 0.0,
    };
    let (npitch, mut npeakanal, npeakout) = (at(1), at(2), at(3));
    if npeakanal == 0.0 && npeakout == 0.0 {
        npeakanal = 1.0;
    }
    let mut pitches = npitch.clamp(0.0, 3.0) as usize;
    if npeakanal > 0.0 && pitches == 0 {
        pitches = 1;
    }
    let mut out = vec!["c:float", "c:bang"];
    out.extend(std::iter::repeat_n("c:list2", pitches));
    out.push("c:float");
    if npeakout > 0.0 {
        out.push("c:list3");
    }
    out
}

/// The creation atoms of a `bonk~` box as `bonk_new` reads and clips them (extra/bonk~/bonk~.c at f009fd8d), each value
/// through a 32-bit float and the integers truncated, as the C converts them.
struct BonkArgs {
    npts: i32,
    hop: i32,
    nsigs: usize,
    nfilters: i32,
    halftones: f64,
    overlap: f64,
    firstbin: f64,
    minbandwidth: f64,
}

/// The flags `bonk_new` takes, each with a float.
const BONK_FLAGS: [&str; 9] = [
    "-npts",
    "-hop",
    "-nsigs",
    "-nfilters",
    "-halftones",
    "-overlap",
    "-firstbin",
    "-minbandwidth",
    "-spew",
];

impl BonkArgs {
    /// Read the atoms: a float first is the old form (the hop, then the signal inputs; `bonk_new` reads no later atom),
    /// anything else pairs of a flag and a float, the last of a repeated flag winning. The error is why the box is not
    /// built, a phrase after the box's text.
    fn read(args: &[Arg]) -> Result<BonkArgs, String> {
        let mut b = BonkArgs {
            npts: 256,
            hop: 128,
            nsigs: 1,
            nfilters: 11,
            halftones: 6.0,
            overlap: 1.0,
            firstbin: 1.0,
            minbandwidth: 1.5,
        };
        let mut nsigs = 1;
        if let Some(Arg::Num(hop)) = args.first() {
            b.hop = *hop as f32 as i32;
            nsigs = match args.get(1) {
                Some(Arg::Num(n)) => *n as f32 as i32,
                _ => 0,
            };
        } else {
            for (k, pair) in args.chunks(2).enumerate() {
                let (flag, value) = match pair {
                    [Arg::Sym(f), rest @ ..] if BONK_FLAGS.contains(&f.as_str()) => match rest {
                        [Arg::Num(x)] => (f.as_str(), *x as f32),
                        _ => {
                            return Err(format!(
                                "has the flag `{}` with no float after it at creation argument {}",
                                f,
                                2 * k
                            ))
                        }
                    },
                    [a, ..] => {
                        let what = match a {
                            Arg::Sym(f) => format!("the flag `{}`", f),
                            Arg::Num(x) => format!("the float {}", x),
                        };
                        return Err(format!(
                            "has {} at creation argument {}, where `bonk~` takes only {}, each with a float",
                            what,
                            2 * k,
                            BONK_FLAGS.map(|f| format!("`{}`", f)).join(" / ")
                        ));
                    }
                    [] => unreachable!("`chunks` gives no empty chunk"),
                };
                match flag {
                    "-npts" => b.npts = value as i32,
                    "-hop" => b.hop = value as i32,
                    "-nsigs" => nsigs = value as i32,
                    "-nfilters" => b.nfilters = value as i32,
                    "-halftones" => b.halftones = f64::from(value),
                    "-overlap" => b.overlap = f64::from(value),
                    "-firstbin" => b.firstbin = f64::from(value),
                    "-minbandwidth" => b.minbandwidth = f64::from(value),
                    _ => {}
                }
            }
        }
        // the constructor's own checks of these three do not reach its analysis, which takes the values as given
        if b.npts < 64 {
            return Err(format!(
                "asks for an analysis of {} points (`-npts`), and `bonk~` is built from 64 points on",
                b.npts
            ));
        }
        if !(1..=64).contains(&b.nfilters) {
            return Err(format!(
                "asks for {} filters (`-nfilters`), and `bonk~` is built with 1 to 64: its raw list has an atom a \
                 filter, and an outlet message at most 64",
                b.nfilters
            ));
        }
        if b.hop < 0 {
            return Err(format!(
                "asks for a hop of {} samples, and with a negative hop `bonk~` writes past its input buffer",
                b.hop
            ));
        }
        b.nsigs = nsigs.clamp(1, 8) as usize;
        if b.halftones < 0.01 {
            b.halftones = 6.0;
        }
        b.halftones = b.halftones.min(12.0);
        b.firstbin = b.firstbin.max(0.5);
        b.overlap = b.overlap.max(1.0);
        Ok(b)
    }

    /// An upper bound on the heap `bonk_new` takes on a 64-bit host, in bytes, each getbytes block rounded to 16 with
    /// its header unit: the template block of no template, the signal inputs, an input buffer each, the filter bank and
    /// its kernels.
    fn heap(&self) -> u64 {
        let block = |n: u64| n.div_ceil(16) * 16 + 16;
        let nsigs = self.nsigs as u64;
        block(0)
            + block(9624 * nsigs)
            + nsigs * block(4 * self.npts as u64)
            + block(48)
            + block(32 * self.nfilters as u64)
            + self
                .kernel_points()
                .into_iter()
                .map(|n| block(8 * n))
                .sum::<u64>()
    }

    /// The points of each kernel `bonk_newfilterbank` makes, by its arithmetic. The C keeps 32-bit floats, and a build
    /// with `-ffast-math` reorders them, so a kernel can be a point longer than exact arithmetic gives, or one more
    /// filter fit below Nyquist: each is counted when it is within 1e-5 of that.
    fn kernel_points(&self) -> Vec<u64> {
        const SLACK: f64 = 1e-5;
        let npts = f64::from(self.npts);
        let h = (2f64.ln() / 12.0 * self.halftones).exp();
        let relspace = (h - 1.0) / (h + 1.0);
        let minbandwidth = self.minbandwidth.max(1.5);
        let mut cf = self.firstbin.max(minbandwidth / 1.5);
        let mut bw = (cf * relspace * self.overlap).max(0.5 * minbandwidth);
        let mut kernels = Vec::new();
        for _ in 0..self.nfilters {
            let points = (npts * 0.75 / bw * (1.0 + SLACK)).floor();
            if cf * (1.0 - SLACK) > f64::from(self.npts / 2) || points < 4.0 {
                break;
            }
            kernels.push(points.min(npts) as u64);
            let next = (cf + bw / self.overlap) / (1.0 - relspace);
            bw = next * self.overlap * relspace;
            if bw < 0.5 * minbandwidth {
                bw = 0.5 * minbandwidth;
                cf += minbandwidth / self.overlap;
            } else {
                cf = next;
            }
        }
        kernels
    }
}

/// The shape of a `bonk~` box: a signal inlet and a raw list (an atom a filter) per signal input, then the cooked list.
fn bonk_shape(args: &[Arg]) -> Result<CreationShape, String> {
    let b = BonkArgs::read(args)?;
    let mut outlets = vec![format!("c:list{}", b.nfilters); b.nsigs];
    outlets.push("c:list3".to_string());
    Ok(CreationShape {
        signal_inlets: Some(b.nsigs),
        outlets,
        heap: Some(b.heap()),
    })
}

/// The most signal inlets a [`CreationShape`] gives.
static SIGNAL_INLETS: [Let; 8] = [const { Let::Signal }; 8];

/// What a box's creation atoms make of a class of [`CREATION_RULES`].
struct CreationShape {
    /// The box's inlets, all signal ones, at most as many as [`SIGNAL_INLETS`]; `None` for the class's `inlets` line.
    signal_inlets: Option<usize>,
    /// The box's outlets as an `outlets` line writes them.
    outlets: Vec<String>,
    /// The constructor's heap in bytes; `None` when the descriptor's rules give it (`heap_ctor`, `heap_shape`).
    heap: Option<u64>,
}

/// A class whose creation atoms choose its lets, or its lets and its heap, by a rule of its C that the descriptor,
/// measured at the default creation, does not hold ([`ExtClass::box_outlets`], [`ExtClass::box_lets`]).
struct CreationRule {
    /// The descriptor's library and its `setup` symbol.
    library: &'static str,
    setup: &'static str,
    /// The shape of a box with these atoms, or why it is not built (a phrase after the box's text).
    shape: fn(&[Arg]) -> Result<CreationShape, String>,
}

const CREATION_RULES: &[CreationRule] = &[
    CreationRule {
        library: "pd-extra",
        setup: "fiddle_tilde_setup",
        shape: |args| {
            Ok(CreationShape {
                signal_inlets: None,
                outlets: fiddle_outlets(args)
                    .into_iter()
                    .map(str::to_string)
                    .collect(),
                heap: None,
            })
        },
    },
    CreationRule {
        library: "pd-extra",
        setup: "bonk_tilde_setup",
        shape: bonk_shape,
    },
];

/// The classes refused on a target, with why: `fiddle~`'s analysis keeps its spectra in locals of `sigfiddle_doit`, a
/// stack frame of about 166 KB that a Cortex-M device's stack does not hold. Each is (the descriptor's library, its
/// `setup` symbol, the target, why).
const TARGET_REFUSED: &[(&str, &str, ExtrtTarget, &str)] = &[(
    "pd-extra",
    "fiddle_tilde_setup",
    ExtrtTarget::Thumbv7em,
    "its analysis (`sigfiddle_doit`) keeps its spectra on the stack, a frame of about 166 KB that a Cortex-M device's \
     stack does not hold",
)];

/// A class whose analysis takes a stack buffer that grows with its analysis size, refused on a target for the boxes
/// whose analysis is at least `min_points`: the points are those of Pd's own rounding, the power of two at or below
/// the creation size, half the box's transform ([`ExtClass::fft_points`]).
struct StackRefusal {
    /// The descriptor's library and its `setup` symbol.
    library: &'static str,
    setup: &'static str,
    target: ExtrtTarget,
    min_points: u32,
    /// The function whose frame takes the buffer, and the buffer's bytes for an analysis of that many points.
    frame: &'static str,
    bytes: fn(u32) -> u64,
}

/// `sigmund~`'s `sigmund_getrawpeaks` takes `sizeof(t_float) * (2*NEGBINS + 6*npts)` bytes through `BUF_ALLOCA`
/// (`NEGBINS` 4): 49,184 bytes at 2048 points, which a Cortex-M device's stack holds, 98,336 at 4096, which it does not.
const STACK_REFUSED: &[StackRefusal] = &[StackRefusal {
    library: "pd-extra",
    setup: "sigmund_tilde_setup",
    target: ExtrtTarget::Thumbv7em,
    min_points: 4096,
    frame: "sigmund_getrawpeaks",
    bytes: |n| 4 * (2 * 4 + 6 * u64::from(n)),
}];

fn target_text(t: ExtrtTarget) -> &'static str {
    match t {
        ExtrtTarget::Native => "the native target",
        ExtrtTarget::Wasm32 => "wasm32",
        ExtrtTarget::Thumbv7em => "thumbv7em",
    }
}

impl ExtClass {
    /// The refusal of a box of the class with creation atoms `args` on `target`: every box of a class of
    /// [`TARGET_REFUSED`], a box of a class of [`STACK_REFUSED`] whose analysis reaches the entry's size; `None` on
    /// every other target, class and box. A box whose transform size is itself refused ([`ExtClass::fft_points`]) is
    /// left to that refusal.
    pub fn target_refusal(&self, target: ExtrtTarget, args: &[Arg]) -> Option<String> {
        let lib = self.library_name();
        if let Some((_, _, t, why)) = TARGET_REFUSED
            .iter()
            .find(|(l, s, t, _)| *l == lib && *s == self.setup && *t == target)
        {
            return Some(format!(
                "`{}`: {}, so it is not lowered for {}",
                self.name,
                why,
                target_text(*t)
            ));
        }
        let r = STACK_REFUSED
            .iter()
            .find(|r| r.library == lib && r.setup == self.setup && r.target == target)?;
        let fft = self.fft_points(args).ok()?;
        let points = if fft < 2 {
            0
        } else {
            (1u32 << (31 - fft.leading_zeros())) / 2
        };
        (points >= r.min_points).then(|| {
            format!(
                "`{}`: an analysis of {} points takes a buffer of {} bytes on the stack (`{}`), more than a \
                 Cortex-M device's stack holds (up to {} points fit), so it is not lowered for {}",
                self.call(args),
                points,
                (r.bytes)(points),
                r.frame,
                r.min_points / 2,
                target_text(r.target)
            )
        })
    }
}

/// The methods whose C function reads more arguments than its class registers it with: Pd calls it with the
/// registered ones, so the function reads the rest from whatever its caller left in their registers, and no build
/// can match what Pd computes from them. Each is (the descriptor's library, its `setup` symbol, the selector, what the
/// function reads).
const UNDEFINED_ARG_METHODS: &[(&str, &str, &str, &str)] = &[(
    "else",
    "wt2d_tilde_setup",
    "n",
    "two floats (the columns and the rows) where the class registers its `n` method with one",
)];

impl ExtClass {
    /// The refusal of a message of `selector` into the first inlet of an instance of `class` (as the box names it)
    /// whose method reads an argument Pd does not pass ([`UNDEFINED_ARG_METHODS`]), or which calls a method of
    /// [`REFUSED_METHODS`] refused whatever its atoms (`bonk~`'s `read`, whose symbol argument no other refusal
    /// would name the method for); `None` for every other method.
    pub fn undefined_arg_refusal(&self, class: &str, selector: &str) -> Option<String> {
        let lib = self.library_name();
        if let Some((.., why)) = REFUSED_METHODS.iter().find(|(l, s, sel, when, _)| {
            *l == lib
                && *s == self.setup
                && *sel == selector
                && matches!(when, MethodRefusal::Always)
        }) {
            return Some(format!("`{}`: {} (a `{}` message)", class, why, selector));
        }
        UNDEFINED_ARG_METHODS
            .iter()
            .find(|(l, setup, sel, _)| *l == lib && *setup == self.setup && *sel == selector)
            .map(|(_, _, _, reads)| {
                format!(
                    "a `{}` message into `{}` calls a C function that reads {}: Pd leaves the rest undefined, which is not built",
                    selector, class, reads
                )
            })
    }
}

/// When a message calling a method of [`REFUSED_METHODS`] is refused.
#[derive(Clone, Copy)]
enum MethodRefusal {
    /// Whatever its atoms.
    Always,
    /// Unless its one atom is a constant 0 (or it has none, which Pd passes as 0).
    UnlessZero,
}

/// The methods a compiled patch does not build, refused by name: `bonk~`'s `read` and `write` open a file
/// (`bonk_read`, `bonk_write`), and its `learn` with a count other than 0 adds a template of 200 floats a signal input at
/// each hit past the learn debounce (`bonk_tick`), so the heap grows with the input and no compile-time cap bounds it;
/// `learn 0` only leaves learn mode. Each is (the descriptor's library, its `setup` symbol, the selector, when, why).
const REFUSED_METHODS: &[(&str, &str, &str, MethodRefusal, &str)] = &[
    (
        "pd-extra",
        "bonk_tilde_setup",
        "read",
        MethodRefusal::Always,
        "a `read` / `write` message reads or writes a file, and a compiled patch has no file system",
    ),
    (
        "pd-extra",
        "bonk_tilde_setup",
        "write",
        MethodRefusal::Always,
        "a `read` / `write` message reads or writes a file, and a compiled patch has no file system",
    ),
    (
        "pd-extra",
        "bonk_tilde_setup",
        "learn",
        MethodRefusal::UnlessZero,
        "a `learn` message grows `bonk~`'s heap at every hit, so only a constant `learn 0` is built",
    ),
];

impl ExtClass {
    /// The refusal of a message of `selector` with the atoms `atoms` (a constant or one only the running patch knows)
    /// into a box of the class when it calls a method of [`REFUSED_METHODS`]; `None` for every other method.
    fn refused_method(&self, selector: &str, atoms: &[AtomValue]) -> Option<String> {
        let lib = self.library_name();
        let (_, _, _, when, why) = REFUSED_METHODS
            .iter()
            .find(|(l, s, sel, _, _)| *l == lib && *s == self.setup && *sel == selector)?;
        let shown = match atoms {
            [] => String::new(),
            [Some(x), ..] => format!(" {}", x),
            [None, ..] => " <value>".to_string(),
        };
        let zero = atoms.is_empty() || (atoms.len() == 1 && atoms[0] == Some(0.0));
        match when {
            MethodRefusal::UnlessZero if zero => None,
            MethodRefusal::UnlessZero if atoms[0].is_none() => Some(format!(
                "`{}`: {}, and the value of this `{}` message only the running patch knows",
                self.name, why, selector
            )),
            _ => Some(format!(
                "`{}`: {} (a `{}{}` message)",
                self.name, why, selector, shown
            )),
        }
    }

    /// The refusal of a box whose creation atoms its class's rule ([`CREATION_RULES`]) gives no shape; `None` for every
    /// other class and box.
    pub fn creation_shape_refusal(&self, args: &[Arg]) -> Option<String> {
        let why = (self.creation_rule()?.shape)(args).err()?;
        Some(format!(
            "`{}` {}, so it is not lowered in libpd / pdlang mode",
            self.call(args),
            why
        ))
    }
}

/// The targets whose externals runtime [`ExtrtCounts::block_bytes`] mirrors: the record sizes of
/// `externals/extrt/extrt.c` depend on the pointer width (and so do the counts of [`ExtClass::extrt_counts`] by target).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtrtTarget {
    /// A 64-bit host (LP64: x86-64, aarch64).
    Native,
    /// `wasm32-unknown-unknown`, the runtime built by wasi-sdk.
    Wasm32,
    /// `thumbv7em-none-eabihf`, the runtime built by `arm-none-eabi-gcc`.
    Thumbv7em,
}

/// `struct pdlang_ext_counts` of `externals/extrt/extrt.c`: the sizes of the tables of one externals block, in the C
/// struct's field order (each an `unsigned` there).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExtrtCounts {
    pub heap_bytes: u64,
    pub obj_bytes: u64,
    pub classes: u64,
    pub methods: u64,
    pub inst: u64,
    pub lets: u64,
    pub sig: u64,
    pub clocks: u64,
    pub syms: u64,
    pub sym_chars: u64,
    pub chain_words: u64,
}

/// (size, alignment) in bytes of each record `extrt_layout` lays out, by target: the header `struct extrt`, then
/// `struct _clock`, `t_class`, `struct meth`, `inst_t`, `t_signal`, `t_inlet *`, `t_int`, `t_symbol`, `struct _inlet`,
/// `struct _outlet`. Measured with `sizeof` and the runtime's `ALIGN_OF` in a unit that includes `extrt.c`, built with
/// `externals/build.sh`'s flags for each target (`cc` on x86-64, wasi-sdk's clang, `arm-none-eabi-gcc`); wasm32 and
/// thumbv7em (both ILP32, an 8-aligned `double`) agree record for record. `make -C tests extlib` compares the blocks
/// these give with the runtime's own `extrt_block_bytes` on each target.
const EXTRT_RECORDS_LP64: [(u64, u64); 11] = [
    (312, 8),
    (48, 8),
    (104, 8),
    (24, 8),
    (88, 8),
    (72, 8),
    (8, 8),
    (8, 8),
    (24, 8),
    (64, 8),
    (32, 8),
];
const EXTRT_RECORDS_ILP32: [(u64, u64); 11] = [
    (208, 8),
    (40, 8),
    (64, 4),
    (16, 4),
    (64, 4),
    (48, 4),
    (4, 4),
    (4, 4),
    (12, 4),
    (36, 4),
    (20, 4),
];

impl ExtrtCounts {
    /// The eleven counts in the C struct's field order.
    pub fn values(&self) -> [u64; 11] {
        [
            self.heap_bytes,
            self.obj_bytes,
            self.classes,
            self.methods,
            self.inst,
            self.lets,
            self.sig,
            self.clocks,
            self.syms,
            self.sym_chars,
            self.chain_words,
        ]
    }

    /// The runtime's `extrt_block_bytes(&counts)` on `target`: `extrt_layout`'s header, then each table at the first
    /// offset its record's alignment divides (the object pool at a multiple of 16), in the runtime's order, the two
    /// character tables unaligned after the outlets, the whole rounded up to a multiple of 16. A patch's block lays out
    /// no heap: `heap_bytes` sizes the memory its start is given apart.
    pub fn block_bytes(&self, target: ExtrtTarget) -> u64 {
        let r = match target {
            ExtrtTarget::Native => &EXTRT_RECORDS_LP64,
            ExtrtTarget::Wasm32 | ExtrtTarget::Thumbv7em => &EXTRT_RECORDS_ILP32,
        };
        let mut off = r[0].0;
        let mut lay = |align: u64, entries: u64, size: u64| {
            off = off.div_ceil(align) * align + entries * size;
        };
        let n = self;
        lay(16, n.obj_bytes, 1);
        lay(r[1].1, n.clocks, r[1].0);
        lay(r[2].1, n.classes, r[2].0);
        lay(r[3].1, n.classes * n.methods, r[3].0);
        lay(r[4].1, n.inst, r[4].0);
        lay(r[5].1, n.inst * n.sig, r[5].0);
        lay(r[6].1, n.inst * n.sig, r[6].0);
        lay(r[7].1, n.inst * n.chain_words, r[7].0);
        lay(r[8].1, n.syms, r[8].0);
        lay(r[9].1, n.lets, r[9].0);
        lay(r[10].1, n.lets, r[10].0);
        lay(1, n.sym_chars, 1);
        lay(1, n.inst * (n.lets + 2), 1);
        lay(16, 0, 1);
        off
    }
}

/// The entry names of the `--ext-path` directory `dir`.
/// A box name `<lib>/<class>` split into `(lib, class)`: one `/`, neither part empty, no `\`, `<lib>` not starting with a
/// dot. Pd searches its path for `<lib>/<class>`, the external `<class>` in the folder of the library `<lib>`, and the
/// class it loads takes the longer name too (src/m_class.c:467-478 at f009fd8d): such a box is the class `<class>` of
/// that library. `None` for any other name.
pub(super) fn lib_prefixed_class(name: &str) -> Option<(&str, &str)> {
    let (lib, class) = name.split_once('/')?;
    if lib.is_empty()
        || class.is_empty()
        || lib.starts_with('.')
        || class.contains(['/', '\\'])
        || lib.contains('\\')
    {
        return None;
    }
    Some((lib, class))
}

fn dir_listing(dir: &str) -> Result<Vec<std::ffi::OsString>, Diag> {
    let err = |e: std::io::Error| {
        diag!("cannot list the --ext-path directory '{}': {}", dir, e).code(Code::ExtDescriptor)
    };
    std::fs::read_dir(dir)
        .map_err(err)?
        .map(|e| e.map(|e| e.file_name()).map_err(err))
        .collect()
}

/// Does `listing` (a directory's entry names) hold `<name>.desc`, compared byte for byte? The file system's own lookup
/// is not asked, so a case-insensitive one finds the same descriptors as a case-sensitive one: `clip~` does not find
/// `Clip~.desc`.
pub(crate) fn desc_in_listing(listing: &[std::ffi::OsString], name: &str) -> bool {
    let want = format!("{}.desc", name);
    listing.iter().any(|f| f.as_os_str() == want.as_str())
}

/// Is `name` a class the lowering builds as a unit (a unit or a mixed class)?
pub(crate) fn is_ext_unit(name: &str) -> bool {
    ext_class(name).is_some_and(ExtClass::is_unit)
}

/// Is `name` a control class (no signal let) the lowering builds?
pub(crate) fn is_ext_control(name: &str) -> bool {
    ext_class(name).is_some_and(ExtClass::is_control)
}

/// Is `name` a mixed class, a unit the queue also calls?
pub(crate) fn is_ext_mixed(name: &str) -> bool {
    ext_class(name).is_some_and(ExtClass::is_mixed)
}

#[cfg(test)]
#[path = "extpath_tests.rs"]
mod extpath_tests;
