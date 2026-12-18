//! The compatibility mode (`-fcompat=`), the precision switch and the per-mode question table
//! (`ModeRules`, docs/DESIGN-mode-rules.md). Every layer asks these, so they sit below the parser:
//! `pdparse` re-exports them under their old paths.

/// Which reference a pd-vs-hvcc behaviour difference follows.
/// The public driver's and the internal render commands' `-fcompat=libpd|hvcc`. Not the parser's
/// `pdtree::Compat` (a separate, internal axis).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CompatMode {
    /// hvcc's kernels and rules: the hvcc parity gate's reference (every hvcc gate passes
    /// `-fcompat=hvcc` explicitly).
    Hvcc,
    /// Vanilla Pd 0.56-5's kernels and rules, exactly.
    Libpd,
    /// libpd's kernels and rules, except the faster kernels listed in [`PDLANG_DEVIATIONS`] (each
    /// virtually indistinguishable from libpd, measured in docs/DESIGN-compat.md "pdlang-mode deviations").
    /// The default (no `-fcompat=`).
    #[default]
    Pdlang,
}

/// The `-fprecision=<double|single>` switch (docs/DESIGN-inexact.md section 5): where Pd computes in
/// double, `Double` keeps Pd's double (the default, the exact build) and `Single` computes in binary32
/// (Pd's formula with float constants, the float libm function, float arithmetic in Pd's order; an
/// inexact build in the pd modes, judged by tolerance). hvcc mode is binary32 throughout whatever it
/// says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Precision {
    #[default]
    Double,
    Single,
}

impl Precision {
    /// Parse the value of `-fprecision=<v>`: `double` or `single`; anything else is `None`.
    pub fn parse(v: &str) -> Option<Precision> {
        match v {
            "double" => Some(Precision::Double),
            "single" => Some(Precision::Single),
            _ => None,
        }
    }

    /// Whether a Pd kernel ([`Kernels::Pd`]) computes in binary32 where Pd uses double:
    /// `Single` in libpd or pdlang mode; never in hvcc mode (its kernels are hvcc's).
    pub fn single_in(self, mode: CompatMode) -> bool {
        self == Precision::Single && mode.rules().kernels() == Kernels::Pd
    }
}

/// One pdlang-mode deviation from libpd, a faster kernel that stays virtually
/// indistinguishable from libpd. `name` is the deviation name used in docs/DESIGN-compat.md and in the
/// pdref gate's deviations file (`<row> <deviation-name> <reason>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Deviation {
    /// The deviation name (e.g. `osc-1word`).
    pub(crate) name: &'static str,
    /// The kernel it changes (e.g. `osc~`).
    pub(crate) kernel: &'static str,
}

/// The one table of pdlang-mode deviations from libpd, by name. A kernel deviation also has its
/// [`FasterKernel`] variant, which its kernel site asks [`ModeRules::faster_kernel`] about; `sample-clock`
/// is answered by [`ModeRules::clock`].
/// `osc-1word`: osc~ keeps a 1-word (32-bit) phase and hvcc's step `(int)(in * f2sc)` with Pd's
/// table and lerp (docs/DESIGN-compat.md "pdlang-mode deviations"), chosen per `osc~` at compile time:
/// the 1-word kernel only for a constant |f| >= max_sr/512 `osc~` with nothing in its left inlet (its
/// step has no bits below 2^-32 cycles there, so it is Pd's exactly at every sr up to
/// `--max-sample-rate`); every other `osc~` runs libpd mode's exact kernel, so it does not drift.
/// `sample-clock`: the run-time queue's and the
/// static schedule's times are i64 counts of 2^-24 samples, and each message is delivered at its own sample
/// (no 64-sample tick gate; env~ / threshold~ / snapshot~ outputs keep their tick timing).
/// pdlang mode rounds `*~` then `+~` as Pd does: Pd's split is faster than a fused `*~` -> `+~` on
/// Cortex-M4 (llvm-mca 3.0 vs 5.0 cycles).
/// `vd-float`: vd~ / delread4~'s interpolation in binary32 instead of Pd's double `1.-frac`
/// term (docs/DESIGN-compat.md).
/// `fft-float`: the block units `fft~` / `ifft~` / `rfft~` / `rifft~` transform in binary32 where Pd (and libpd mode) use double
/// (docs/DESIGN-compat.md).
/// `minmax-nm`: `max~` / `min~` / `clip~` keep Pd's compare-and-select with `nnan nsz` on the compares and selects, so
/// LLVM may pick the target's single min / max instruction (Cortex-M7 `vmaxnm` / `vminnm`); it differs from Pd only
/// where a NaN or a signed zero reaches one of them (docs/DESIGN-compat.md).
pub(crate) const PDLANG_DEVIATIONS: &[Deviation] = &[
    Deviation {
        name: "osc-1word",
        kernel: "osc~",
    },
    Deviation {
        name: "sample-clock",
        kernel: "control queue / static schedule",
    },
    Deviation {
        name: "vd-float",
        kernel: "vd~ / delread4~",
    },
    Deviation {
        name: "fft-float",
        kernel: "fft~ / ifft~ / rfft~ / rifft~",
    },
    Deviation {
        name: "minmax-nm",
        kernel: "max~ / min~ / clip~",
    },
];

impl CompatMode {
    /// Parse the value of `-fcompat=<v>`: `hvcc`, `libpd` or `pdlang`; anything else (the old `pd`
    /// and `owl` too) is `None`.
    pub fn parse(v: &str) -> Option<CompatMode> {
        match v {
            "libpd" => Some(CompatMode::Libpd),
            "pdlang" => Some(CompatMode::Pdlang),
            "hvcc" => Some(CompatMode::Hvcc),
            _ => None,
        }
    }

    /// Whether this mode follows hvcc's kernels and rules: hvcc mode only.
    pub fn follows_hvcc(self) -> bool {
        self == CompatMode::Hvcc
    }

    /// Whether this mode follows vanilla Pd's kernels and rules (libpd and
    /// pdlang). Where pdlang departs from libpd, the site asks [`ModeRules`] its question instead.
    pub fn follows_pd(self) -> bool {
        matches!(self, CompatMode::Libpd | CompatMode::Pdlang)
    }

    /// Whether the pdlang-mode deviation `name` is on in this mode: only in
    /// pdlang mode and only if [`PDLANG_DEVIATIONS`] lists it.
    pub fn deviates(self, name: &str) -> bool {
        self == CompatMode::Pdlang && PDLANG_DEVIATIONS.iter().any(|d| d.name == name)
    }

    /// This mode's answers to the per-mode questions.
    pub fn rules(self) -> &'static ModeRules {
        match self {
            CompatMode::Hvcc => &ModeRules::HVCC,
            CompatMode::Libpd => &ModeRules::LIBPD,
            CompatMode::Pdlang => &ModeRules::PDLANG,
        }
    }
}

/// How the front end reads an atom's text as a number or a symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtomReading {
    /// Pd's `binbuf_text` typing (src/m_binbuf.c): `inf`, `nan`, `infinity` and `+5` are symbols, and a
    /// patch file is read as vanilla Pd reads it.
    PdBinbuf,
    /// Python's `float()`, as hvcc's pd2hv reads an atom: `inf`, `nan` and `+5` are numbers, and a patch
    /// file is read as pd2hv reads it.
    PythonFloat,
}

/// Whose language an `expr` / `expr~` / `fexpr~` box is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExprDialect {
    /// Pd's `expr` family (src/x_vexp*.c): its functions and operators, with `fexpr~`.
    PdVexp,
    /// hvcc's `expr` and `expr~`, without `fexpr~`.
    HvccExpr,
}

/// Whose rules a control binop or unop (`+`, `/`, `%`, `log`, `exp`, ...) computes and reads its
/// creation arguments by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArithRules {
    /// Pd's src/x_arithmetic.c: its operators, its `log` / `exp`, a symbol creation argument fails the
    /// box's creation.
    PdArithmetic,
    /// hvcc's control arithmetic and its argument reading.
    Hvcc,
}

/// Whose words a refusal or warning that both modes make carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusalText {
    /// The pd-mode text: what vanilla Pd does with the form, or which pdlang rule refuses it
    /// (the `*_PD` texts, the words a raising site picks), and libpd as the host that receives a message.
    PdMode,
    /// hvcc mode's text: the form as hvcc builds or refuses it.
    Hvcc,
}

/// Whose order things run in: the loadbangs, the receivers of one name, the DSP sort of delay lines and
/// `s~` / `r~`, a loop's steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderRules {
    /// Pd's order: its load-time walk of the loadbangs, the newest-bound receiver first, its DSP sort.
    Pd,
    /// hvcc's order: its init priorities and its reordering of the graph (`lower/hv_order.rs`).
    Hvcc,
}

/// How the DSP graph is read: reblocked canvases and `switch~`, boxes that never fire, a signal object's
/// control outlet, a self-connection, an unconnected `delwrite~` or `vcf~` inlet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphRules {
    /// Pd's reading of the graph, as vanilla Pd builds its DSP chain and runs the patch.
    Pd,
    /// hvcc's reading of the graph, its unverified shapes refused.
    Hvcc,
}

/// What the host sees: the receives and parameters exposed, the GUI host (`-fhost-gui`), `print`'s text,
/// `adc~` / `dac~` channels, embedded sound files, the flags a mode accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostRules {
    /// Pd's host interface, as libpd's: every plain receive a host entry when asked, the GUI host, `print`
    /// with `atom_string`'s quoting, Pd's channel rule.
    Pd,
    /// hvcc's host interface: `@hv_param` / `@hv_event` receives, hvcc's print, no GUI host, no
    /// `-fprecision=double`.
    Hvcc,
}

/// When a message takes effect and how times are counted: the run-time queue's, the static schedule's and
/// the timed path's clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Pd's clock: a message takes effect at the start of the 64-sample tick that holds its time, counted in
    /// Pd's double time (src/m_sched.c).
    PdTicks,
    /// The sample clock (the `sample-clock` deviation): times are i64 counts of 2^-24 samples and a message
    /// takes effect at its own sample.
    SampleClock,
    /// hvcc's clock: times are its truncated sample counts.
    Hvcc,
}

impl Clock {
    /// Whether this is one of the pd modes' clocks, Pd's ticks or the sample clock.
    pub fn is_pd(self) -> bool {
        self != Clock::Hvcc
    }
}

/// Which kernel computes a signal object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kernels {
    /// Pd's kernels (src/d_*.c), pdlang mode's faster kernels ([`FasterKernel`]) apart.
    Pd,
    /// hvcc's kernels.
    Hvcc,
}

/// Whose arrays and tables a patch has: `garray`, `tabsend~` / `tabreceive~` by name, `array` / `text`
/// boxes and a table's size rules, or hvcc's `@hv_table` tables, their splicing and reader order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TableModel {
    /// Pd's arrays, as vanilla Pd keeps them (src/g_array.c, src/d_array.c).
    Pd,
    /// hvcc's tables.
    Hvcc,
}

/// Which control route carries a patch (the static schedule, the timed path or the run-time queue) and
/// whether control values are lifted to run time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteRules {
    /// Pd's: a class whose state Pd keeps per box sends the patch to the queue, and a value reaching a
    /// signal object is lifted.
    Pd,
    /// hvcc's: its entries to the queue (`hv_*_entry`), and no lift.
    Hvcc,
}

/// What a float (or another message) into a signal object's inlet does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalInletRule {
    /// Pd's: the inlet's scalar while no signal is connected (src/d_ugen.c), or the object's own method
    /// (`vcf~`'s `ft1`, `phasor~`'s phase, `line~`, `threshold~`'s `set`).
    Pd,
    /// hvcc's: the message dropped, kept as a control value, or refused.
    Hvcc,
}

/// Whose message rules hold: the atom forms, conversions and methods of the message system (an empty
/// symbol held, a bang into a list's inlet, `trigger`'s casts, `$` and `\;` in a message box, `pack` /
/// `unpack` / `route` / `select` with symbols, the "no method" posts).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRules {
    /// Pd's message system (src/m_*.c, src/x_*.c).
    Pd,
    /// hvcc's.
    Hvcc,
}

/// Which object model a box of a class gets. The question is the mode's, not the class's: each site
/// names its class in its own guard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassModel {
    /// Pd's: the class as vanilla Pd and its libraries define it (src/*.c, the externals' sources).
    Pd,
    /// hvcc's: pd2hv's library of the class, or a class only hvcc has.
    Hvcc,
}

/// A pdlang-mode faster kernel: a kernel deviation of [`PDLANG_DEVIATIONS`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FasterKernel {
    /// `osc-1word`: `osc~`'s 1-word phase.
    Osc1Word,
    /// `vd-float`: `vd~` / `delread4~`'s binary32 interpolation.
    VdFloat,
    /// `fft-float`: the FFT block units' binary32 transform.
    FftFloat,
    /// `minmax-nm`: `max~` / `min~` / `clip~`'s `nnan nsz` compares and selects.
    MinmaxNm,
}

impl FasterKernel {
    /// Every faster kernel.
    pub const ALL: [FasterKernel; 4] = [
        FasterKernel::Osc1Word,
        FasterKernel::VdFloat,
        FasterKernel::FftFloat,
        FasterKernel::MinmaxNm,
    ];

    /// Its deviation name, as [`PDLANG_DEVIATIONS`] and docs/DESIGN-compat.md list it.
    pub fn name(self) -> &'static str {
        match self {
            FasterKernel::Osc1Word => "osc-1word",
            FasterKernel::VdFloat => "vd-float",
            FasterKernel::FftFloat => "fft-float",
            FasterKernel::MinmaxNm => "minmax-nm",
        }
    }
}

/// One mode's answers to the questions whose answer depends on the compatibility mode, one method per
/// question (docs/DESIGN-mode-rules.md section 2). A site asks its question here in place of testing the
/// mode itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeRules {
    atom_reading: AtomReading,
    expr_dialect: ExprDialect,
    arith_rules: ArithRules,
    refusal_text: RefusalText,
    order_rules: OrderRules,
    clock: Clock,
    graph_rules: GraphRules,
    host_rules: HostRules,
    kernels: Kernels,
    faster_kernels: bool,
    table_model: TableModel,
    route_rules: RouteRules,
    signal_inlet_rule: SignalInletRule,
    message_rules: MessageRules,
    class_model: ClassModel,
}

impl ModeRules {
    /// hvcc mode's answers.
    pub const HVCC: ModeRules = ModeRules {
        atom_reading: AtomReading::PythonFloat,
        expr_dialect: ExprDialect::HvccExpr,
        arith_rules: ArithRules::Hvcc,
        refusal_text: RefusalText::Hvcc,
        order_rules: OrderRules::Hvcc,
        clock: Clock::Hvcc,
        graph_rules: GraphRules::Hvcc,
        host_rules: HostRules::Hvcc,
        kernels: Kernels::Hvcc,
        faster_kernels: false,
        table_model: TableModel::Hvcc,
        route_rules: RouteRules::Hvcc,
        signal_inlet_rule: SignalInletRule::Hvcc,
        message_rules: MessageRules::Hvcc,
        class_model: ClassModel::Hvcc,
    };
    /// libpd mode's answers.
    pub const LIBPD: ModeRules = ModeRules {
        atom_reading: AtomReading::PdBinbuf,
        expr_dialect: ExprDialect::PdVexp,
        arith_rules: ArithRules::PdArithmetic,
        refusal_text: RefusalText::PdMode,
        order_rules: OrderRules::Pd,
        clock: Clock::PdTicks,
        graph_rules: GraphRules::Pd,
        host_rules: HostRules::Pd,
        kernels: Kernels::Pd,
        faster_kernels: false,
        table_model: TableModel::Pd,
        route_rules: RouteRules::Pd,
        signal_inlet_rule: SignalInletRule::Pd,
        message_rules: MessageRules::Pd,
        class_model: ClassModel::Pd,
    };
    /// pdlang mode's answers.
    pub const PDLANG: ModeRules = ModeRules {
        atom_reading: AtomReading::PdBinbuf,
        expr_dialect: ExprDialect::PdVexp,
        arith_rules: ArithRules::PdArithmetic,
        refusal_text: RefusalText::PdMode,
        order_rules: OrderRules::Pd,
        clock: Clock::SampleClock,
        graph_rules: GraphRules::Pd,
        host_rules: HostRules::Pd,
        kernels: Kernels::Pd,
        faster_kernels: true,
        table_model: TableModel::Pd,
        route_rules: RouteRules::Pd,
        signal_inlet_rule: SignalInletRule::Pd,
        message_rules: MessageRules::Pd,
        class_model: ClassModel::Pd,
    };

    /// How an atom's text is read: Pd's `binbuf_text` in libpd and pdlang mode, Python's `float()` (pd2hv)
    /// in hvcc mode.
    pub fn atom_reading(&self) -> AtomReading {
        self.atom_reading
    }

    /// Whose `expr` language a box is read and evaluated in: Pd's (`fexpr~` included) in libpd and pdlang
    /// mode, hvcc's in hvcc mode.
    pub fn expr_dialect(&self) -> ExprDialect {
        self.expr_dialect
    }

    /// Whose control arithmetic a binop or unop follows: Pd's `x_arithmetic.c` in libpd and pdlang mode,
    /// hvcc's in hvcc mode.
    pub fn arith_rules(&self) -> ArithRules {
        self.arith_rules
    }

    /// Whose words a refusal or warning both modes make carries: the pd-mode text in libpd and pdlang
    /// mode, hvcc's in hvcc mode.
    pub fn refusal_text(&self) -> RefusalText {
        self.refusal_text
    }

    /// Whose order the loadbangs, a name's receivers, the DSP sort and a loop follow: Pd's in libpd and
    /// pdlang mode, hvcc's in hvcc mode.
    pub fn order_rules(&self) -> OrderRules {
        self.order_rules
    }

    /// When a message takes effect and how times are counted: Pd's ticks in libpd mode, the sample clock in
    /// pdlang mode, hvcc's sample counts in hvcc mode.
    pub fn clock(&self) -> Clock {
        self.clock
    }

    /// How the DSP graph is read (reblocked canvases and `switch~`, boxes that never fire, a signal
    /// object's control outlet, a self-connection, an unconnected `delwrite~` or `vcf~` inlet): Pd's in
    /// libpd and pdlang mode, hvcc's in hvcc mode.
    pub fn graph_rules(&self) -> GraphRules {
        self.graph_rules
    }

    /// What the host sees (the receives and parameters exposed, the GUI host, `print`'s text, `adc~` /
    /// `dac~` channels, embedded sound files, the flags a mode accepts): Pd's in libpd and pdlang mode,
    /// hvcc's in hvcc mode.
    pub fn host_rules(&self) -> HostRules {
        self.host_rules
    }

    /// Which kernel computes a signal object: Pd's (src/d_*.c) in libpd and pdlang mode, pdlang mode's
    /// faster kernels apart ([`ModeRules::faster_kernel`]), hvcc's in hvcc mode.
    pub fn kernels(&self) -> Kernels {
        self.kernels
    }

    /// Whether a faster kernel replaces Pd's: every one in pdlang mode, none in libpd or hvcc mode.
    pub fn faster_kernel(&self, _kernel: FasterKernel) -> bool {
        self.faster_kernels
    }

    /// Whose arrays and tables a patch has (`garray`, `tabsend~` / `tabreceive~` by name, `array` / `text`
    /// boxes, a table's size rules; or `@hv_table`, its splicing and reader order): Pd's in libpd and
    /// pdlang mode, hvcc's in hvcc mode.
    pub fn table_model(&self) -> TableModel {
        self.table_model
    }

    /// Which control route carries a patch (static schedule, timed path, run-time queue) and whether
    /// control values are lifted to run time: Pd's in libpd and pdlang mode (a class whose state Pd keeps
    /// per box sends the patch to the queue; a value reaching a signal object is lifted), hvcc's in hvcc
    /// mode (its entries to the queue, no lift).
    pub fn route_rules(&self) -> RouteRules {
        self.route_rules
    }

    /// What a float (or another message) into a signal object's inlet does: Pd's rule in libpd and pdlang
    /// mode (the inlet's scalar while no signal is connected, or the object's own method), hvcc's in hvcc
    /// mode (the message dropped, kept as a control value, or refused).
    pub fn signal_inlet_rule(&self) -> SignalInletRule {
        self.signal_inlet_rule
    }

    /// Whose message rules hold (the atom forms, conversions and methods of the message system: an empty
    /// symbol, a bang into a list's inlet, `trigger`'s casts, `$` and `\;` in a message box, `pack` /
    /// `unpack` / `route` / `select` with symbols, the "no method" posts): Pd's in libpd and pdlang mode,
    /// hvcc's in hvcc mode.
    pub fn message_rules(&self) -> MessageRules {
        self.message_rules
    }

    /// Which object model a box of a class gets: Pd's in libpd and pdlang mode (the class as vanilla Pd
    /// and its libraries define it), hvcc's in hvcc mode (pd2hv's library, the classes only hvcc has).
    pub fn class_model(&self) -> ClassModel {
        self.class_model
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three modes; pdlang follows Pd like libpd, with an empty deviation table.
    #[test]
    fn compat_modes_and_deviation_table() {
        assert_eq!(CompatMode::parse("hvcc"), Some(CompatMode::Hvcc));
        assert_eq!(CompatMode::parse("libpd"), Some(CompatMode::Libpd));
        assert_eq!(CompatMode::parse("pdlang"), Some(CompatMode::Pdlang));
        assert_eq!(CompatMode::parse("pd"), None);
        assert_eq!(CompatMode::parse("pdlib"), None); // rename: keep (the old name, no alias)
        assert_eq!(CompatMode::default(), CompatMode::Pdlang);
        assert!(!CompatMode::Hvcc.follows_pd());
        assert!(CompatMode::Libpd.follows_pd());
        assert!(CompatMode::Pdlang.follows_pd());
        // The deviations, each on only in pdlang mode.
        assert_eq!(
            PDLANG_DEVIATIONS,
            &[
                Deviation {
                    name: "osc-1word",
                    kernel: "osc~"
                },
                Deviation {
                    name: "sample-clock",
                    kernel: "control queue / static schedule"
                },
                Deviation {
                    name: "vd-float",
                    kernel: "vd~ / delread4~"
                },
                Deviation {
                    name: "fft-float",
                    kernel: "fft~ / ifft~ / rfft~ / rifft~"
                },
                Deviation {
                    name: "minmax-nm",
                    kernel: "max~ / min~ / clip~"
                }
            ]
        );
        // minmax-nm, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("minmax-nm"));
        assert!(!CompatMode::Libpd.deviates("minmax-nm"));
        assert!(!CompatMode::Hvcc.deviates("minmax-nm"));
        // fft-float, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("fft-float"));
        assert!(!CompatMode::Libpd.deviates("fft-float"));
        assert!(!CompatMode::Hvcc.deviates("fft-float"));
        // vd-float, on only in pdlang mode.
        assert!(CompatMode::Pdlang.deviates("vd-float"));
        assert!(!CompatMode::Libpd.deviates("vd-float"));
        assert!(!CompatMode::Hvcc.deviates("vd-float"));
        // fma-fuse is no deviation: no mode deviates by it.
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!m.deviates("fma-fuse"));
        }
        assert!(CompatMode::Pdlang.deviates("sample-clock"));
        assert!(!CompatMode::Libpd.deviates("sample-clock"));
        assert!(!CompatMode::Hvcc.deviates("sample-clock"));
        assert!(CompatMode::Pdlang.deviates("osc-1word"));
        assert!(!CompatMode::Libpd.deviates("osc-1word"));
        assert!(!CompatMode::Hvcc.deviates("osc-1word"));
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert!(!m.deviates("osc1word"));
        }
    }

    /// The three modes parse and `owl` does not (the OWL build is a device-flag build); only hvcc
    /// mode follows hvcc's rules, only the pd modes Pd's.
    #[test]
    fn three_modes_parse_and_hvcc_alone_follows_hvcc() {
        assert_eq!(CompatMode::parse("owl"), None);
        let all = [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang];
        for m in ["hvcc", "libpd", "pdlang"] {
            assert!(CompatMode::parse(m).is_some(), "{m}");
        }
        let hvcc: Vec<bool> = all.iter().map(|m| m.follows_hvcc()).collect();
        let pd: Vec<bool> = all.iter().map(|m| m.follows_pd()).collect();
        assert_eq!(hvcc, [true, false, false]);
        assert_eq!(pd, [false, true, true]);
    }

    #[test]
    fn each_mode_has_its_own_rules() {
        assert_eq!(CompatMode::Hvcc.rules(), &ModeRules::HVCC);
        assert_eq!(CompatMode::Libpd.rules(), &ModeRules::LIBPD);
        assert_eq!(CompatMode::Pdlang.rules(), &ModeRules::PDLANG);
    }

    #[test]
    fn atom_reading_is_pds_in_the_pd_modes_and_pythons_in_hvcc_mode() {
        assert_eq!(
            CompatMode::Hvcc.rules().atom_reading(),
            AtomReading::PythonFloat
        );
        assert_eq!(
            CompatMode::Libpd.rules().atom_reading(),
            AtomReading::PdBinbuf
        );
        assert_eq!(
            CompatMode::Pdlang.rules().atom_reading(),
            AtomReading::PdBinbuf
        );
    }

    #[test]
    fn expr_dialect_is_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(
            CompatMode::Hvcc.rules().expr_dialect(),
            ExprDialect::HvccExpr
        );
        assert_eq!(
            CompatMode::Libpd.rules().expr_dialect(),
            ExprDialect::PdVexp
        );
        assert_eq!(
            CompatMode::Pdlang.rules().expr_dialect(),
            ExprDialect::PdVexp
        );
    }

    #[test]
    fn arith_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().arith_rules(), ArithRules::Hvcc);
        assert_eq!(
            CompatMode::Libpd.rules().arith_rules(),
            ArithRules::PdArithmetic
        );
        assert_eq!(
            CompatMode::Pdlang.rules().arith_rules(),
            ArithRules::PdArithmetic
        );
    }

    #[test]
    fn refusal_text_is_the_pd_modes_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().refusal_text(), RefusalText::Hvcc);
        assert_eq!(
            CompatMode::Libpd.rules().refusal_text(),
            RefusalText::PdMode
        );
        assert_eq!(
            CompatMode::Pdlang.rules().refusal_text(),
            RefusalText::PdMode
        );
    }

    #[test]
    fn order_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().order_rules(), OrderRules::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().order_rules(), OrderRules::Pd);
        assert_eq!(CompatMode::Pdlang.rules().order_rules(), OrderRules::Pd);
    }

    #[test]
    fn graph_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().graph_rules(), GraphRules::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().graph_rules(), GraphRules::Pd);
        assert_eq!(CompatMode::Pdlang.rules().graph_rules(), GraphRules::Pd);
    }

    #[test]
    fn host_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().host_rules(), HostRules::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().host_rules(), HostRules::Pd);
        assert_eq!(CompatMode::Pdlang.rules().host_rules(), HostRules::Pd);
    }

    #[test]
    fn clock_is_pds_ticks_in_libpd_mode_the_sample_clock_in_pdlang_mode_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().clock(), Clock::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().clock(), Clock::PdTicks);
        assert_eq!(CompatMode::Pdlang.rules().clock(), Clock::SampleClock);
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(m.rules().clock().is_pd(), m.follows_pd(), "{m:?}");
        }
    }

    #[test]
    fn kernels_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().kernels(), Kernels::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().kernels(), Kernels::Pd);
        assert_eq!(CompatMode::Pdlang.rules().kernels(), Kernels::Pd);
        assert!(!Precision::Single.single_in(CompatMode::Hvcc));
        assert!(Precision::Single.single_in(CompatMode::Libpd));
        assert!(Precision::Single.single_in(CompatMode::Pdlang));
        assert!(!Precision::Double.single_in(CompatMode::Pdlang));
    }

    #[test]
    fn table_model_is_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().table_model(), TableModel::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().table_model(), TableModel::Pd);
        assert_eq!(CompatMode::Pdlang.rules().table_model(), TableModel::Pd);
    }

    #[test]
    fn route_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().route_rules(), RouteRules::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().route_rules(), RouteRules::Pd);
        assert_eq!(CompatMode::Pdlang.rules().route_rules(), RouteRules::Pd);
    }

    #[test]
    fn signal_inlet_rule_is_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(
            CompatMode::Hvcc.rules().signal_inlet_rule(),
            SignalInletRule::Hvcc
        );
        assert_eq!(
            CompatMode::Libpd.rules().signal_inlet_rule(),
            SignalInletRule::Pd
        );
        assert_eq!(
            CompatMode::Pdlang.rules().signal_inlet_rule(),
            SignalInletRule::Pd
        );
    }

    #[test]
    fn message_rules_are_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().message_rules(), MessageRules::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().message_rules(), MessageRules::Pd);
        assert_eq!(CompatMode::Pdlang.rules().message_rules(), MessageRules::Pd);
    }

    #[test]
    fn class_model_is_pds_in_the_pd_modes_and_hvccs_in_hvcc_mode() {
        assert_eq!(CompatMode::Hvcc.rules().class_model(), ClassModel::Hvcc);
        assert_eq!(CompatMode::Libpd.rules().class_model(), ClassModel::Pd);
        assert_eq!(CompatMode::Pdlang.rules().class_model(), ClassModel::Pd);
    }

    #[test]
    fn faster_kernels_are_on_in_pdlang_mode_only() {
        for k in FasterKernel::ALL {
            assert!(!CompatMode::Hvcc.rules().faster_kernel(k), "{k:?}");
            assert!(!CompatMode::Libpd.rules().faster_kernel(k), "{k:?}");
            assert!(CompatMode::Pdlang.rules().faster_kernel(k), "{k:?}");
        }
    }

    /// The deviation table, the faster kernels and `clock()` agree: each faster kernel is on exactly
    /// where its table name deviates, and every table name is a faster kernel's or `sample-clock`.
    #[test]
    fn faster_kernels_and_the_deviation_table_agree() {
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            for k in FasterKernel::ALL {
                assert_eq!(
                    m.rules().faster_kernel(k),
                    m.deviates(k.name()),
                    "{m:?} {k:?}"
                );
            }
        }
        for d in PDLANG_DEVIATIONS {
            assert!(
                d.name == "sample-clock" || FasterKernel::ALL.iter().any(|k| k.name() == d.name),
                "{}",
                d.name
            );
        }
    }

    #[test]
    fn clock_is_the_sample_clock_exactly_where_the_sample_clock_deviation_is_on() {
        for m in [CompatMode::Hvcc, CompatMode::Libpd, CompatMode::Pdlang] {
            assert_eq!(
                m.rules().clock() == Clock::SampleClock,
                m.deviates("sample-clock"),
                "{m:?}"
            );
        }
    }
}
