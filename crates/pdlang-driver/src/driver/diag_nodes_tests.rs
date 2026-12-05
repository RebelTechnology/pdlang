#[test]
#[ignore]
fn dump_places() {
    let path = std::env::var("DUMP_PD").unwrap();
    let mode = match std::env::var("DUMP_MODE").as_deref() {
        Ok("hvcc") => pdlang_front::pdparse::CompatMode::Hvcc,
        Ok("pdlang") => pdlang_front::pdparse::CompatMode::Pdlang,
        _ => pdlang_front::pdparse::CompatMode::Libpd,
    };
    let want: Vec<usize> = std::env::var("DUMP_NODES")
        .unwrap_or_default()
        .split(',')
        .filter_map(|s| s.parse().ok())
        .collect();
    let text = std::fs::read_to_string(&path).unwrap();
    let (p, info) = pdlang_front::pdtree::load_patch_file_include(&path, &text, mode, &[]).unwrap();
    let mut out = String::new();
    for n in &p.nodes {
        let pl = info.places.get(&n.index);
        if want.is_empty() || want.iter().any(|w| w / (1 << 20) == n.index / (1 << 20)) {
            out.push_str(&format!(
                "{} {} {:?} | {:?}\n",
                n.index,
                n.name,
                n.args,
                pl.map(|q| (&q.file, q.ordinal, &q.class, &q.text, &q.canvas_path, q.instances.iter().map(|i| (&i.text, &i.file, i.line)).collect::<Vec<_>>()))
            ));
        }
    }
    out.push_str(&format!("canvases {:?}\nhv_tree {:?}\n", p.canvases, p.hv_tree));
    std::fs::write(std::env::var("DUMP_OUT").unwrap(), out).unwrap();
}
