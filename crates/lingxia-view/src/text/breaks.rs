//! Break opportunities inside addresses and URLs, which UAX #14 treats as one unbreakable word:
//! without them a long one only breaks where `overflow-wrap` runs out of room, mid-letter.
//!
//! An email address reads as one value: line breaking (`text::lines`) keeps it whole where it
//! fits a line, and takes the opportunities opened here where it does not.

use std::sync::atomic::{AtomicUsize, Ordering};

use parley::{LineBreakContext, LineBreakOverrideFn};

/// An email address or a URL in a text, as char indices.
struct Link {
    start: usize,
    /// The `@` of an email address.
    at: Option<usize>,
    end: usize,
}

/// Whether `text` may hold an address or a URL, at a glance.
fn may_link(text: &str) -> bool {
    text.contains(['@', '/']) || text.contains("www.")
}

/// Each address and URL in `text`, as the byte offsets of its start, its `@` when it is an email
/// address, and its end.
pub(crate) fn link_spans(text: &str) -> Vec<(usize, Option<usize>, usize)> {
    if !may_link(text) {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let bytes: Vec<usize> = text
        .char_indices()
        .map(|(at, _)| at)
        .chain([text.len()])
        .collect();
    links(&chars)
        .iter()
        .map(|link| {
            (
                bytes[link.start],
                link.at.map(|at| bytes[at]),
                bytes[link.end],
            )
        })
        .collect()
}

/// The override for `text`, or `None` when it holds no address or URL. With `anywhere`
/// (`word-break: break-all`) it closes no break.
pub(crate) fn overrides(text: &str, anywhere: bool) -> Option<Box<LineBreakOverrideFn>> {
    if !may_link(text) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let mut decisions = decisions(&chars);
    if anywhere {
        for open in &mut decisions {
            *open = open.filter(|open| *open);
        }
    }
    if decisions.iter().all(Option::is_none) {
        return None;
    }
    // Parley asks for every adjacent pair in order, skipping only pairs around a mandatory
    // break; those always hold a break character, so the next matching pair is the one asked.
    let cursor = AtomicUsize::new(1);
    Some(Box::new(move |cx: LineBreakContext| {
        let mut at = if cx.before_before.is_none() {
            1
        } else {
            cursor.load(Ordering::Relaxed)
        };
        while at < chars.len() {
            if chars[at - 1] == cx.before && chars[at] == cx.after {
                cursor.store(at + 1, Ordering::Relaxed);
                return decisions[at];
            }
            at += 1;
        }
        None
    }))
}

/// The addresses and URLs of `chars`, in order. Each ends where its own characters do, so text in
/// a script written without spaces, right beside it, keeps its breaks.
fn links(chars: &[char]) -> Vec<Link> {
    let mut links = Vec::new();
    let mut from = 0;
    while from < chars.len() {
        if !in_link(chars[from]) {
            from += 1;
            continue;
        }
        let to = (from..chars.len())
            .find(|&i| !in_link(chars[i]))
            .unwrap_or(chars.len());
        let url = url_start(&chars[from..to]).map_or(to, |start| from + start);
        let mut free = from;
        for at in from..url {
            if let Some(email) = email(&chars[..url], free, at) {
                free = email.end;
                links.push(email);
            }
        }
        if url < to {
            links.push(Link {
                start: url,
                at: None,
                end: to,
            });
        }
        from = to;
    }
    links
}

/// A character an address or URL may hold: printable ASCII, and letters of scripts that put
/// spaces between words (those before Thai, and the Latin and Greek extensions).
fn in_link(c: char) -> bool {
    c.is_ascii_graphic()
        || (c.is_alphanumeric() && (c < '\u{e00}' || ('\u{1e00}'..'\u{2000}').contains(&c)))
}

/// Where a URL, `scheme://…` or `www.…`, starts in `run`; it goes on to the run's end.
fn url_start(run: &[char]) -> Option<usize> {
    if run.len() > 4 && matches!(run[..4], ['w' | 'W', 'w' | 'W', 'w' | 'W', '.']) {
        return Some(0);
    }
    let colon = run.windows(3).position(|w| w == [':', '/', '/'])?;
    let scheme = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    Some(
        (0..colon)
            .rev()
            .take_while(|&i| scheme(run[i]))
            .last()
            .unwrap_or(colon),
    )
}

/// The email address whose `@` is at `at`, starting no earlier than `from`.
fn email(chars: &[char], from: usize, at: usize) -> Option<Link> {
    let letter = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric());
    if chars[at] != '@' || at <= from || !letter(at - 1) || !letter(at + 1) {
        return None;
    }
    let start = (from..at)
        .rev()
        .take_while(|&i| letter(i) || matches!(chars[i], '.' | '_' | '-' | '+'))
        .last()?;
    // A sentence's own full stop is not the domain's.
    let end = (at + 1..chars.len())
        .take_while(|&i| letter(i) || matches!(chars[i], '.' | '-'))
        .filter(|&i| letter(i))
        .last()?;
    Some(Link {
        start,
        at: Some(at),
        end: end + 1,
    })
}

/// Per char index `i`, the decision for the pair `(i - 1, i)`. In a URL: a break after `@`, `-`
/// or a run of `/`, and before `.`. In an email address: before the `@` and before each dot of
/// the domain. A break that would leave one or two letters alone at the end is dropped when an
/// earlier break exists; every other pair inside is closed. Text outside defers to UAX #14, save
/// that a list of addresses without spaces breaks between them.
fn decisions(chars: &[char]) -> Vec<Option<bool>> {
    let mut out = vec![None; chars.len()];
    for Link { start, at, end } in links(chars) {
        let token = &chars[start..end];
        // Letters from each position to the token's end, counted from the back.
        let mut tail = vec![0usize; token.len() + 1];
        for i in (0..token.len()).rev() {
            tail[i] = tail[i + 1] + usize::from(token[i].is_alphanumeric());
        }
        let mut earlier = false;
        for i in 1..token.len() {
            let open = match (at, token[i - 1], token[i]) {
                (Some(at), _, '@') => start + i == at,
                (Some(at), b, '.') => start + i > at && b.is_alphanumeric(),
                (Some(_), ..) => false,
                (None, '@' | '-', a) => a.is_alphanumeric(),
                (None, '/', a) => a != '/',
                (None, b, '.') => b.is_alphanumeric(),
                _ => false,
            };
            out[start + i] = Some(open && (!earlier || tail[i] > 2));
            earlier |= open;
        }
        if at.is_some() && start > 0 && matches!(chars[start - 1], ',' | ';') {
            out[start] = Some(true);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::decisions;

    fn opportunities(text: &str) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let out = decisions(&chars);
        let mut pieces = Vec::new();
        let mut from = 0;
        for (i, decision) in out.iter().enumerate() {
            if *decision == Some(true) {
                pieces.push(chars[from..i].iter().collect());
                from = i;
            }
        }
        pieces.push(chars[from..].iter().collect());
        pieces
    }

    #[test]
    fn an_address_breaks_before_the_at_and_the_domain_dots() {
        assert_eq!(
            opportunities("ana.maria@example.com"),
            ["ana.maria", "@example", ".com"]
        );
        // A two-letter top-level domain is not left alone when an earlier break exists.
        assert_eq!(opportunities("ana@example.co"), ["ana", "@example.co"]);
        assert_eq!(opportunities("a@b.io"), ["a", "@b.io"]);
    }

    #[test]
    fn a_url_breaks_after_each_slash_run_and_before_dots() {
        assert_eq!(
            opportunities("https://docs.example.com/guide/long-page"),
            [
                "https://", "docs", ".example", ".com/", "guide/", "long-", "page"
            ]
        );
        // A trailing sentence period stays on its word.
        assert_eq!(
            opportunities("See www.example.com."),
            ["See www", ".example", ".com."]
        );
    }

    #[test]
    fn plain_words_and_fractions_defer_to_unicode() {
        let chars: Vec<char> = "1/2 and/or e.g. done".chars().collect();
        assert!(decisions(&chars).iter().all(Option::is_none));
    }
}
