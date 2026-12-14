//! Reading the error `just` prints when a justfile doesn't compile:
//!
//! ```text
//! error: variable `nope` not defined
//!  ——▶ sub/inc.just:2:10
//!   │
//! 2 │   echo {{nope}}
//!   │          ^^^^
//! ```
//!
//! The path is relative to the root justfile's directory; the line is
//! 1-based and the column a 1-based byte offset in that line.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JustError {
    pub message: String,
    /// The file the error is in, as just printed it, and its location.
    pub location: Option<Location>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub file: String,
    /// 0-based.
    pub line: usize,
    /// 0-based byte column.
    pub column: usize,
    /// Bytes underlined (at least 1).
    pub width: usize,
}

pub fn parse(stderr: &str) -> Option<JustError> {
    let mut lines = stderr.lines().skip_while(|l| !l.starts_with("error"));
    let first = lines.next()?;
    let mut message = first
        .trim_start_matches("error")
        .trim_start_matches(':')
        .trim()
        .to_owned();
    let rest: Vec<&str> = lines.collect();
    let arrow = rest
        .iter()
        .position(|l| l.trim_start().starts_with("——▶") || l.trim_start().starts_with("-->"));
    // Continuation lines of the message, before the location.
    for l in rest.iter().take(arrow.unwrap_or(0)) {
        let l = l.trim();
        if !l.is_empty() {
            message.push(' ');
            message.push_str(l);
        }
    }
    let location = arrow.and_then(|i| {
        let spec = rest[i]
            .trim_start()
            .trim_start_matches("——▶")
            .trim_start_matches("-->")
            .trim();
        let mut parts = spec.rsplitn(3, ':');
        let column: usize = parts.next()?.trim().parse().ok()?;
        let line: usize = parts.next()?.trim().parse().ok()?;
        let file = parts.next()?.to_owned();
        let width = rest[i + 1..]
            .iter()
            .find(|l| l.contains('^') && l.trim_start().starts_with('│'))
            .map_or(1, |l| l.chars().filter(|&c| c == '^').count().max(1));
        Some(Location {
            file,
            line: line.saturating_sub(1),
            column: column.saturating_sub(1),
            width,
        })
    });
    Some(JustError { message, location })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_located_errors() {
        let e = parse(
            "error: variable `nope` not defined\n ——▶ sub/inc.just:2:10\n  │\n2 │   echo {{nope}}\n  │          ^^^^\n",
        )
        .unwrap();
        assert_eq!(e.message, "variable `nope` not defined");
        assert_eq!(
            e.location,
            Some(Location {
                file: "sub/inc.just".into(),
                line: 1,
                column: 9,
                width: 4
            })
        );
    }

    #[test]
    fn parses_errors_without_location() {
        let e = parse("error: Justfile does not contain recipe `x`\n").unwrap();
        assert_eq!(e.location, None);
        assert!(parse("").is_none());
    }

    #[test]
    fn keeps_paths_with_colons() {
        let e = parse("error: x\n ——▶ C:/p/justfile:3:1\n  │\n3 │ a\n  │ ^\n").unwrap();
        assert_eq!(e.location.unwrap().file, "C:/p/justfile");
    }
}
