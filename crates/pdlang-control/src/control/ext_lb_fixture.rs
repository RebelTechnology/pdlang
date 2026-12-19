//! The fixture descriptors of ELSE's `lb` and `loadbanger` that the desugaring's tests (`ext_tests.rs`) and the
//! queue's (`ext_q_tests.rs`) register.
use super::ExtClass;

/// Load descriptors of `lb` and `loadbanger` of the library `else` (one bang outlet, a `loadbang` method), as a
/// compile with ELSE's descriptors on `--ext-path` does (once per process: the tests run in parallel and the
/// registry is the process's).
pub(in crate::control) fn load_else_lb() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(write_and_load_else_lb);
}

fn write_and_load_else_lb() {
    let d = std::env::temp_dir().join(format!("pdlang_ext_elselb_{}", std::process::id()));
    std::fs::create_dir_all(&d).expect("temp dir");
    for name in ["lb", "loadbanger"] {
        let text = format!(
            "class              {name}\nsetup              {name}_setup\n\
             library            else 0000000  fixture.c  sha256 {sha}  licence WTFPL\n\
             pd                 0.56-5 f009fd8d  extrt 1\ncreation           A_GIMME\ninlets             c\n\
             outlets            c:bang\nmethods            bang anything loadbang(F) click(fffff)\n\
             size               88\nheap_ctor          const 0\nheap_msg           0\nclocks             1\n\
             alloc_in_perform   no\nemits_from_perform no\nvariadic           none\n\
             sends              bang=0:1 anything=0:1 loadbang=0:1 click=0:1\n",
            name = name,
            sha = "0".repeat(64)
        );
        std::fs::write(d.join(format!("{}.desc", name)), text).expect("write");
    }
    ExtClass::load_ext_path(&[d.to_string_lossy().to_string()], &["lb", "loadbanger"])
        .expect("loads");
}
