//! `soundfiler read` embedding (soundfiler.rs): the load cascade model, Pd's read logic (`soundfiler_read`, B1-B14 of
//! docs/DESIGN-soundfiler.md) and the rewrite of the patch. The decoder is a stand-in ([`fake`]): the real one is the
//! driver's (`driver/soundfile.rs`, tested on the probes' files there).

use super::*;
use crate::pdparse::CompatMode;
use pdlang_front::ids::NodeId;

/// A stand-in decoder: a file `F <frames> <held> <channels>` promises `frames` frames and holds `held`; sample `j`
/// of channel `c` is `j + 1 + 1000 c` (after the skip, so a skip shows); `bad` is Pd's unreadable header.
fn fake(b: &[u8], skip: u64) -> Result<Decoded, DecodeError> {
    let t = String::from_utf8_lossy(b);
    let w: Vec<u64> = t
        .split_whitespace()
        .skip(1)
        .map(|x| x.parse().unwrap())
        .collect();
    if !t.starts_with('F') {
        return Err(DecodeError::Header("unknown header format"));
    }
    let (frames, held, ch) = (w[0].saturating_sub(skip), w[1].saturating_sub(skip), w[2]);
    Ok(Decoded {
        sample_rate: 44100,
        header_size: 44,
        channels: ch as u32,
        bytes_per_sample: 2,
        big_endian: false,
        frames,
        data: (0..ch)
            .map(|c| {
                (0..held)
                    .map(|j| (j + skip + 1 + 1000 * c) as f32)
                    .collect()
            })
            .collect(),
    })
}

struct Tmp(PathBuf);
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A folder holding `p.pd` (`body` after the canvas line) and the sound files `files`.
fn tmp(tag: &str, body: &str, files: &[(&str, &str)]) -> (Tmp, String, String) {
    let d = std::env::temp_dir().join(format!("pdlang_sf_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    for (n, t) in files {
        std::fs::write(d.join(n), t).unwrap();
    }
    let text = format!("#N canvas 0 0 450 300 12;\n{}", body);
    let path = d.join("p.pd").to_string_lossy().to_string();
    std::fs::write(&path, &text).unwrap();
    (Tmp(d), path, text)
}

fn embed_all() -> Embed {
    Embed {
        all: true,
        files: Vec::new(),
        decode: fake,
    }
}

/// Load `p.pd` in `mode` and embed with `e`: the patch and the warnings, or the refusal.
fn run(path: &str, text: &str, mode: CompatMode, e: &Embed) -> (Result<Patch, Diag>, Vec<Warning>) {
    let (mut p, _) = crate::pdtree::load_patch_file_include(path, text, mode, &[]).expect("loads");
    p.compat = mode;
    let (r, w) = warn::collect(|| embed_reads(&mut p, path, text, &[], e));
    (r.map(|()| p), w)
}

fn table(p: &Patch, name: &str) -> Vec<f32> {
    let a = p.arrays.iter().find(|a| a.name == name).expect("table");
    assert_eq!(a.values.len().to_string(), a.size);
    a.values
        .iter()
        .map(|v| v.parse::<f64>().unwrap() as f32)
        .collect()
}

fn read_of(p: &Patch) -> EmbeddedRead {
    p.nodes
        .iter()
        .find_map(EmbeddedRead::of)
        .expect("an embedded soundfiler")
}

/// `[loadbang] -> [<msg>( -> [soundfiler]` with table `t` of `size` points holding 7s, and a second table `u` of 5.
fn direct(msg: &str, size: usize) -> String {
    format!(
        "#N canvas 0 0 450 300 (subpatch) 0;\n#X array t {} float 0;\n#A 0 {};\n#X restore 20 80 graph;\n\
         #N canvas 0 0 450 300 (subpatch) 0;\n#X array u 5 float 0;\n#X restore 20 80 graph;\n\
         #X obj 20 20 loadbang;\n#X msg 20 50 {};\n#X obj 20 80 soundfiler;\n#X obj 20 110 print f;\n\
         #X connect 2 0 3 0;\n#X connect 3 0 4 0;\n#X connect 4 0 5 0;\n",
        size,
        vec!["7"; size].join(" "),
        msg
    )
}

/// B1: `-resize` gives the table the file's length; the info list and frames are the outputs; the message box sends
/// a bang; `soundfile-embedded` names the file and the table.
#[test]
fn resize_read_fills_the_table() {
    let (_d, path, text) = tmp(
        "resize",
        &direct("read -resize x.snd t", 10),
        &[("x.snd", "F 6 6 1")],
    );
    let (p, w) = run(&path, &text, CompatMode::Libpd, &embed_all());
    let p = p.expect("embeds");
    assert_eq!(table(&p, "t"), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    let rd = read_of(&p);
    assert_eq!(
        (rd.info, rd.endian.as_str(), rd.frames, rd.posts.len()),
        ([44100.0, 44.0, 1.0, 2.0], "l", 6.0, 0)
    );
    let msg = p.nodes.iter().find(|n| n.name == "msg").unwrap();
    assert_eq!(msg.body, vec!["bang"]);
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].name, warn::SOUNDFILE_EMBEDDED);
    assert!(
        w[0].ends_with("(6 frames, 1 channels, 24 bytes in the object) for table 't'"),
        "{}",
        w[0].text
    );
}

/// B2: without `-resize` a long table keeps its size, zeroed past the file; a short one takes the first frames. B10:
/// `-skip`. B7: a table past the file's channels is zeroed.
#[test]
fn no_resize_skip_and_channels() {
    let (_d, path, text) = tmp("long", &direct("read x.snd t", 8), &[("x.snd", "F 6 6 1")]);
    let p = run(&path, &text, CompatMode::Pdlang, &embed_all())
        .0
        .unwrap();
    assert_eq!(table(&p, "t"), vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.0, 0.0]);
    assert_eq!(read_of(&p).frames, 6.0);
    let (_d, path, text) = tmp(
        "short",
        &direct("read -skip 2 x.snd t", 3),
        &[("x.snd", "F 6 6 1")],
    );
    let p = run(&path, &text, CompatMode::Libpd, &embed_all())
        .0
        .unwrap();
    assert_eq!(table(&p, "t"), vec![3.0, 4.0, 5.0]);
    assert_eq!(read_of(&p).frames, 3.0);
    let (_d, path, text) = tmp(
        "chans",
        &direct("read -resize x.snd t u", 3),
        &[("x.snd", "F 4 4 1")],
    );
    let p = run(&path, &text, CompatMode::Libpd, &embed_all())
        .0
        .unwrap();
    assert_eq!(table(&p, "t"), vec![1.0, 2.0, 3.0, 4.0]);
    assert_eq!(table(&p, "u"), vec![0.0; 4]);
}

/// B3 (`-maxsize` posts and truncates), B12 (a truncated file posts Pd's warning), B13 (no frames: `resize failed`,
/// the table keeps point 0 at length 1), B4 (a missing file: Pd's error, `0 0 0 0 l`, the table untouched,
/// `soundfile-not-found`), B9 (no table: the header's frames).
#[test]
fn pds_posts_and_failures() {
    let posts = |body: &str, file: &str| {
        let (_d, path, text) = tmp("posts", body, &[("x.snd", file)]);
        let (p, w) = run(&path, &text, CompatMode::Libpd, &embed_all());
        let p = p.unwrap();
        (read_of(&p), table(&p, "t"), w)
    };
    let (rd, t, _) = posts(&direct("read -maxsize 4 x.snd t", 10), "F 6 6 1");
    assert_eq!(
        rd.posts,
        vec![(
            "error".to_string(),
            words("[soundfiler] read: truncated to 4 elements")
        )]
    );
    assert_eq!((rd.frames, t.len()), (4.0, 4));
    let (rd, t, _) = posts(&direct("read -resize x.snd t", 10), "F 6 2 1");
    assert_eq!(
        rd.posts,
        vec![(
            "warning".to_string(),
            words("soundfile x.snd header promised 6 points but file was truncated to 2")
        )]
    );
    assert_eq!((rd.frames, t), (2.0, vec![1.0, 2.0, 0.0, 0.0, 0.0, 0.0]));
    let (rd, t, _) = posts(&direct("read -resize x.snd t", 10), "F 0 0 1");
    assert_eq!(
        rd.posts,
        vec![(
            "error".to_string(),
            words("[soundfiler] read: resize failed")
        )]
    );
    assert_eq!((rd.frames, rd.info[0], t), (0.0, 44100.0, vec![7.0]));
    let (rd, t, w) = posts(&direct("read -resize nofile.snd t", 4), "F 6 6 1");
    assert_eq!(
        rd.posts,
        vec![(
            "error".to_string(),
            words("[soundfiler] read: nofile.snd: No such file or directory")
        )]
    );
    assert_eq!(
        (rd.info, rd.endian.as_str(), rd.frames, t),
        ([0.0; 4], "l", 0.0, vec![7.0; 4])
    );
    assert_eq!(w[0].name, warn::SOUNDFILE_NOT_FOUND);
    let (rd, _, w) = posts(&direct("read -resize x.snd t", 4), "bad");
    assert_eq!(rd.posts[0].1.last().map(|s| s.as_str()), Some("format"));
    assert_eq!(w[0].name, warn::SOUNDFILE_NOT_FOUND);
    let (rd, t, _) = posts(&direct("read x.snd", 4), "F 6 6 1");
    assert_eq!((rd.frames, t), (6.0, vec![7.0; 4]));
}

fn words(s: &str) -> Vec<String> {
    s.split(' ').map(|w| w.to_string()).collect()
}

/// The corpus's chain (`[file( -> [t a b] -> [symbol $0-sample] / [pack s s] -> [read -resize $1 $2(`) is folded:
/// the read names `../`-free `x.snd` and table `1001-sample`.
#[test]
fn the_corpus_chain_is_resolved() {
    let body = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array \\$0-sample 10 float 0;\n#X restore 20 80 graph;\n\
                #X obj 20 20 loadbang;\n#X msg 20 50 x.snd;\n#X obj 20 80 t a b;\n#X obj 120 80 symbol \\$0-sample;\n\
                #X obj 20 110 pack s s;\n#X msg 20 140 read -resize \\$1 \\$2;\n#X obj 20 170 soundfiler;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 3 1 4 0;\n\
                #X connect 4 0 5 1;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    let (_d, path, text) = tmp("corpus", body, &[("x.snd", "F 3 3 1")]);
    let p = run(&path, &text, CompatMode::Libpd, &embed_all())
        .0
        .unwrap();
    assert_eq!(table(&p, "1001-sample"), vec![1.0, 2.0, 3.0]);
    assert_eq!(read_of(&p).frames, 3.0);
}

/// Refused by name: `write`, `-ascii`, `-raw`, Pd's usage error, a table the patch lacks (B6), a read that may
/// come after load.
#[test]
fn refusals_name_their_cause() {
    let cases: [(&str, &str); 6] = [
        ("write x.snd t", SF_WRITE_REFUSAL),
        ("read -ascii x.snd t", "a `-ascii` read is not built"),
        ("read -raw 0 1 2 l x.snd t", "a `-raw` read is not built"),
        ("read", "usage error (no file name)"),
        (
            "read -bogus x.snd t",
            "usage error (the unknown flag `-bogus`)",
        ),
        ("read x.snd nope", "(Pd posts \"no such table\""),
    ];
    for (m, want) in cases {
        let (_d, path, text) = tmp("refuse", &direct(m, 4), &[("x.snd", "F 6 6 1")]);
        let e = run(&path, &text, CompatMode::Libpd, &embed_all())
            .0
            .expect_err(m);
        assert!(
            e.text().starts_with("control: `soundfiler` (node 4): ") && e.text().contains(want),
            "{}: {}",
            m,
            e
        );
    }
    // A host-sendable receive into the read's message box: a read at run time.
    let body = format!(
        "{}#X obj 120 20 r again;\n#X connect 6 0 3 0;\n",
        direct("read x.snd t", 4)
    );
    let (_d, path, text) = tmp("rt", &body, &[("x.snd", "F 6 6 1")]);
    let e = run(&path, &text, CompatMode::Libpd, &embed_all())
        .0
        .expect_err("run time");
    assert!(
        e.text().contains(SF_RUNTIME_REFUSAL) && e.text().contains("(`r`, node 6, "),
        "{}",
        e
    );
}

/// hvcc mode and a compile without the options leave the patch as it was; `--embed-file` embeds only the read that
/// finds its file, and one no read uses warns `unused-embed-file`.
#[test]
fn only_the_selected_reads_are_embedded() {
    let (d, path, text) = tmp(
        "sel",
        &direct("read -resize x.snd t", 4),
        &[("x.snd", "F 6 6 1"), ("y.snd", "F 1 1 1")],
    );
    let (before, _) =
        crate::pdtree::load_patch_file_include(&path, &text, CompatMode::Hvcc, &[]).unwrap();
    let (p, w) = run(&path, &text, CompatMode::Hvcc, &embed_all());
    let mut b = before.clone();
    b.compat = CompatMode::Hvcc;
    assert_eq!((p.unwrap(), w), (b, vec![]));
    let only = |f: &str| Embed {
        all: false,
        files: vec![d.0.join(f)],
        decode: fake,
    };
    let (p, w) = run(&path, &text, CompatMode::Libpd, &only("x.snd"));
    assert_eq!(table(&p.unwrap(), "t").len(), 6);
    assert_eq!(w.len(), 1);
    let (p, w) = run(&path, &text, CompatMode::Libpd, &only("y.snd"));
    let p = p.unwrap();
    assert!(p.nodes.iter().any(|n| n.name == "soundfiler"));
    assert_eq!(table(&p, "t"), vec![7.0; 4]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].name, warn::UNUSED_EMBED_FILE);
}

/// Load `p.pd` in `mode` and make its reads host-loaded: the patch and the warnings, or the refusal.
fn run_host(path: &str, text: &str, mode: CompatMode) -> (Result<Patch, Diag>, Vec<Warning>) {
    let (mut p, _) = crate::pdtree::load_patch_file_include(path, text, mode, &[]).expect("loads");
    p.compat = mode;
    let (r, w) = warn::collect(|| host_reads(&mut p, text));
    (r.map(|()| p), w)
}

/// Without embedding, a load-time read becomes a host read ([`SF_HOST`] with its [`HostRead`]s): the corpus chain's
/// name is resolved, the message box sends a bang, and a second `-resize` read of one table warns
/// `soundfile-reread`. Tables of different lengths switch `-resize` on (B8). hvcc mode is unchanged.
#[test]
fn load_time_reads_go_to_the_host() {
    let body = "#N canvas 0 0 450 300 (subpatch) 0;\n#X array \\$0-sample 10 float 0;\n#X restore 20 80 graph;\n\
                #X obj 20 20 loadbang;\n#X msg 20 50 x.snd;\n#X obj 20 80 t a b;\n#X obj 120 80 symbol \\$0-sample;\n\
                #X obj 20 110 pack s s;\n#X msg 20 140 read -skip 3 -resize \\$1 \\$2;\n#X obj 20 170 soundfiler;\n\
                #X connect 1 0 2 0;\n#X connect 2 0 3 0;\n#X connect 3 0 5 0;\n#X connect 3 1 4 0;\n\
                #X connect 4 0 5 1;\n#X connect 5 0 6 0;\n#X connect 6 0 7 0;\n";
    let (_d, path, text) = tmp("host", body, &[]);
    let (p, w) = run_host(&path, &text, CompatMode::Libpd);
    let p = p.unwrap();
    assert!(w.is_empty(), "{:?}", w);
    let reads = p.nodes.iter().find_map(HostRead::of).expect("a host read");
    assert_eq!(
        reads,
        vec![HostRead {
            dir: String::new(),
            file: "x.snd".into(),
            skip: 3,
            max_frames: u32::MAX,
            resize: true,
            tables: vec!["1001-sample".into()],
        }]
    );
    assert_eq!(
        p.node(NodeId::new(6)).unwrap().body,
        vec!["bang".to_string()]
    );
    let (h, _) = run_host(&path, &text, CompatMode::Hvcc);
    assert!(h.unwrap().nodes.iter().any(|n| n.name == "soundfiler"));
    // Two reads at load: two host reads in the cascade's order, the second warned.
    let two = direct("read -resize a.snd t", 4).replace(
        "#X connect 2 0 3 0;",
        "#X msg 20 50 read -maxsize 9 b.snd t u;\n#X connect 2 0 3 0;\n#X connect 2 0 6 0;\n#X connect 6 0 4 0;",
    );
    let (_d2, path, text) = tmp("host2", &two, &[]);
    let (p, w) = run_host(&path, &text, CompatMode::Libpd);
    let reads = p.unwrap().nodes.iter().find_map(HostRead::of).unwrap();
    assert_eq!(reads.len(), 2);
    assert_eq!(
        (
            reads[1].file.as_str(),
            reads[1].max_frames,
            reads[1].tables.len()
        ),
        ("b.snd", 9, 2)
    );
    assert_eq!(w.len(), 1, "{:?}", w);
    assert_eq!(w[0].name, warn::SOUNDFILE_REREAD);
    // B8: `a` (4 points) and `u` (5) without `-resize`.
    let (_d3, path, text) = tmp("host3", &direct("read a.snd t u", 4), &[]);
    let reads = run_host(&path, &text, CompatMode::Libpd)
        .0
        .unwrap()
        .nodes
        .iter()
        .find_map(HostRead::of)
        .unwrap();
    assert!(reads[0].resize);
}
