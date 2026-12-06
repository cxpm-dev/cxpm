/// Quote one argument for a POSIX shell (ninja runs commands through `/bin/sh`).
pub fn quote(arg: &str) -> String {
    let safe = !arg.is_empty()
        && arg
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "_-./=+,:@%".contains(c));
    if safe {
        arg.to_string()
    } else {
        format!("'{}'", arg.replace('\'', r"'\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::quote;

    #[test]
    fn plain_args_are_untouched() {
        assert_eq!(quote("-std=c++20"), "-std=c++20");
        assert_eq!(quote("-DNAME=1"), "-DNAME=1");
    }

    #[test]
    fn unsafe_args_are_quoted() {
        assert_eq!(quote("has space"), "'has space'");
        assert_eq!(quote(""), "''");
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote("-DX=\"y\""), "'-DX=\"y\"'");
    }
}
