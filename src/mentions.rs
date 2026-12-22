//! `@handle` mentions in message text. The server resolves what this finds against the
//! room's members once, at send time; clients read the resolved `mentions` field.

/// Every handle `text` names (`@ada`, `@ada/cc`), lowercased, in order of first
/// appearance, without repeats. A handle counts only as a whole: `@ada/ccx` is not
/// `@ada/cc`, `@ada/cc` is not `@ada`, and `bob@ada.dev` names no one. Handles inside
/// inline code or fenced code (backtick runs) are ignored.
pub fn parse_mentions(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found: Vec<String> = vec![];
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'`' => {
                let run = backticks(bytes, i);
                // An unclosed run is plain text; a closed one hides everything up to its
                // closing run of the same length.
                i = match closing(bytes, i + run, run) {
                    Some(end) => end + run,
                    None => i + run,
                };
            }
            b'@' if i == 0 || !is_handle_byte(bytes[i - 1]) => {
                let start = i + 1;
                let mut end = start;
                while end < bytes.len() && is_handle_byte(bytes[end]) {
                    end += 1;
                }
                // Handle bytes are ASCII, so `end` is a char boundary.
                let token = &text[start..end];
                let parts: Vec<&str> = token.split('/').collect();
                if parts.len() <= 2 && parts.iter().all(|p| !p.is_empty()) {
                    let handle = format!("@{}", token.to_ascii_lowercase());
                    if !found.contains(&handle) {
                        found.push(handle);
                    }
                }
                i = end;
            }
            _ => i += 1,
        }
    }
    found
}

/// Bytes that continue a handle; one of these right after a handle means it was part of
/// a longer word.
fn is_handle_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"_-/".contains(&b)
}

fn backticks(bytes: &[u8], at: usize) -> usize {
    bytes[at..].iter().take_while(|&&b| b == b'`').count()
}

/// Where the next run of exactly `run` backticks at or after `from` starts.
fn closing(bytes: &[u8], from: usize, run: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let len = backticks(bytes, i);
            if len == run {
                return Some(i);
            }
            i += len;
        } else {
            i += 1;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::parse_mentions;

    #[test]
    fn whole_handles_ignoring_case_in_order_without_repeats() {
        assert_eq!(
            parse_mentions("@ada/cc asked @Ada/Scout, then @ADA/cc again; cc @bob."),
            vec!["@ada/cc", "@ada/scout", "@bob"]
        );
    }

    #[test]
    fn person_and_agent_handles_are_different_mentions() {
        assert_eq!(parse_mentions("@ada/cc only"), vec!["@ada/cc"]);
        assert_eq!(parse_mentions("@ada only"), vec!["@ada"]);
        assert_eq!(parse_mentions("@ada and @ada/cc"), vec!["@ada", "@ada/cc"]);
    }

    #[test]
    fn punctuation_ends_a_handle_but_longer_words_do_not_count() {
        assert_eq!(
            parse_mentions("(@ada), @bob: hi @carl! @dan? \"@eve\""),
            vec!["@ada", "@bob", "@carl", "@dan", "@eve"]
        );
        assert_eq!(parse_mentions("mail bob@ada.dev"), Vec::<String>::new());
        assert_eq!(
            parse_mentions("@ada/cc/x @ada/ @ @/cc"),
            Vec::<String>::new()
        );
        assert_eq!(parse_mentions("@ada/ccx"), vec!["@ada/ccx"]);
    }

    #[test]
    fn code_spans_and_fences_hide_handles() {
        assert_eq!(parse_mentions("run `@ada/cc` for @bob"), vec!["@bob"]);
        assert_eq!(
            parse_mentions("```\n@ada says hi\n```\n@carl, ``a ` @dan``"),
            vec!["@carl"]
        );
        // An unclosed backtick is plain text.
        assert_eq!(parse_mentions("it's ` @ada"), vec!["@ada"]);
    }
}
