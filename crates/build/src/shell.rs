/// Quote one argument for the shell ninja uses: `/bin/sh` on Unix, and on
/// Windows the program's own command-line parsing (`CommandLineToArgvW` rules).
pub fn quote(arg: &str, windows: bool) -> String {
    let safe_extra = if windows {
        "_-./=+,:@%\\"
    } else {
        "_-./=+,:@%"
    };
    let safe = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || safe_extra.contains(c));
    if safe {
        arg.to_string()
    } else if windows {
        quote_windows(arg)
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

/// Backslashes are literal unless they come before a `"`; then they (and the
/// quote) must be escaped.
fn quote_windows(arg: &str) -> String {
    let mut out = String::from("\"");
    let mut backslashes = 0;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.push_str(&"\\".repeat(backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.push_str(&"\\".repeat(backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.push_str(&"\\".repeat(backslashes * 2));
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn plain_args_are_untouched() {
        for windows in [false, true] {
            assert_eq!(quote("-std=c++20", windows), "-std=c++20");
            assert_eq!(quote("-DNAME=1", windows), "-DNAME=1");
        }
        assert_eq!(quote(r"-IC:\x\include", true), r"-IC:\x\include");
    }

    #[test]
    fn unsafe_args_are_quoted_for_sh() {
        assert_eq!(quote("has space", false), "'has space'");
        assert_eq!(quote("", false), "''");
        assert_eq!(quote("it's", false), r"'it'\''s'");
        assert_eq!(quote("-DX=\"y\"", false), "'-DX=\"y\"'");
    }

    #[test]
    fn unsafe_args_are_quoted_for_windows() {
        assert_eq!(quote("has space", true), "\"has space\"");
        assert_eq!(quote("", true), "\"\"");
        assert_eq!(quote("-DX=\"y\"", true), r#""-DX=\"y\"""#);
        assert_eq!(quote(r"C:\my dir\", true), r#""C:\my dir\\""#);
        assert_eq!(quote(r#"a\"b"#, true), r#""a\\\"b""#);
    }
}
