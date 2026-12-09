//! A send / receive name holding a dollar the pd modes' load kept as written (`[s \$1-stop]` in a root patch, Pd's
//! name `$1-stop`): [`kept_dollar_symbol`] admits it as a bus name, every other `$`, backslash or quote is refused.
//! The renders against libpd are the OWL patch library's FmDroneDelay and FmDronePoly plibpd rows.
use super::*;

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
