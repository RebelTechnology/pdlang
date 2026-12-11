//! A send / receive name holding a dollar the pd modes' load kept as written (`\$1-stop`, Pd's name `$1-stop`):
//! [`kept_dollar_symbol`] admits it as a bus name, its bus key the `$1-stop` a literal `$` spells too
//! (`dolrecv_tests.rs`); every other backslash or quote is refused. The renders against libpd are the OWL patch
//! library's FmDroneDelay and FmDronePoly plibpd rows.
use super::*;

#[test]
fn a_kept_dollar_and_a_literal_one_have_one_bus_key() {
    for (kept, lit) in [
        ("\\$1-stop", "$1-stop"),
        ("\\$1-\\$10", "$1-$10"),
        ("a-\\$100-b", "a-$100-b"),
    ] {
        assert!(
            kept_dollar_symbol(kept) && !kept_dollar_symbol(lit),
            "{}",
            kept
        );
        assert_eq!(bus_key(kept), bus_key(lit), "{}", kept);
        assert_eq!(bus_key(lit).as_deref(), Some(lit));
    }
}

#[test]
fn a_kept_dollar_with_a_number_is_a_bus_name() {
    for s in ["\\$1-stop", "\\$1-\\$10", "a-\\$100-b", "\\$-1x", "\\$+2"] {
        assert!(kept_dollar_symbol(s), "{}", s);
    }
}

#[test]
fn other_dollars_backslashes_and_quotes_are_not() {
    for s in [
        "stop", "", "\\$", "\\$x", "$1-stop", "\\$1-\"a", "\\$1\\,", "a\\b", "\\$1 b",
    ] {
        assert!(!kept_dollar_symbol(s), "{}", s);
    }
}
