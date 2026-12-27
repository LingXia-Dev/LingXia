//! JSON with the line of every key and value, so that what is wrong in a theme file is said at its
//! place.

#[derive(Clone, Debug)]
pub struct Node {
    pub line: usize,
    pub value: Json,
}

#[derive(Clone, Debug)]
pub enum Json {
    /// `null`, `true` or `false`, as written.
    Word(&'static str),
    Number(f64),
    Text(String),
    List(Vec<Node>),
    /// In the order of the file, a key written twice included.
    Object(Vec<Entry>),
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub key: String,
    pub line: usize,
    pub node: Node,
}

/// The document, or the line where it stops being JSON and what to do about it.
pub fn parse(text: &str) -> Result<Node, (usize, String)> {
    // Some editors begin a file with a byte order mark.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.trim().is_empty() {
        let why = r##"the file is empty; write { "accent": "#2563eb" }"##;
        return Err((1, why.to_owned()));
    }
    // serde_json decides what JSON is, and how deep it may go; the reader below only adds lines.
    if let Err(error) = serde_json::from_str::<serde_json::Value>(text) {
        return Err(why(text, &error));
    }
    let mut reader = Reader {
        text,
        at: 0,
        line: 1,
    };
    Ok(reader.node())
}

/// Where the mistake behind `error` is, and what to do: the parser stops a little after most.
fn why(text: &str, error: &serde_json::Error) -> (usize, String) {
    let start = text
        .split_inclusive('\n')
        .take(error.line().max(1) - 1)
        .map(str::len)
        .sum::<usize>();
    let bytes = text.as_bytes();
    let at = (start + error.column().saturating_sub(1)).min(bytes.len());
    let line_of = |at: usize| 1 + bytes[..at].iter().filter(|&&byte| byte == b'\n').count();
    let here = bytes.get(at).copied().unwrap_or(0);
    let before = bytes[..at]
        .iter()
        .rposition(|byte| !byte.is_ascii_whitespace());
    let last = before.map_or(0, |before| bytes[before]);
    let line = line_of(at);
    let said = error.to_string();
    if said.starts_with("recursion limit") {
        return (
            line,
            "lists and objects lie too deep in each other here".to_owned(),
        );
    }
    if error.is_eof() {
        let why = r#"the file ends too early: a }, a ] or a " is missing"#;
        return (line_of(before.unwrap_or(0)), why.to_owned());
    }
    let end = char::from(here);
    match here {
        b'}' | b']' if last == b',' => {
            let comma = line_of(before.unwrap_or(0));
            (comma, format!("a comma stands before {end}; take it out"))
        }
        b'/' => (
            line,
            "a theme file has no comments; take this one out".to_owned(),
        ),
        b'#' => (line, "a color stands in double quotes".to_owned()),
        b'\'' => (line, "names and values stand in double quotes".to_owned()),
        b'"' | b'{' | b'['
            if matches!(last, b'"' | b'}' | b']') || last.is_ascii_alphanumeric() =>
        {
            let comma = line_of(before.unwrap_or(0));
            (comma, "a comma is missing after this".to_owned())
        }
        _ if here.is_ascii_alphabetic() && matches!(last, b'{' | b',' | b':' | b'[') => {
            (line, "names and values stand in double quotes".to_owned())
        }
        _ => {
            let why = said.split(" at line ").next().unwrap_or(&said);
            (line, format!("not JSON: {why}"))
        }
    }
}

/// Reads text already known to be JSON.
struct Reader<'a> {
    text: &'a str,
    at: usize,
    line: usize,
}

impl Reader<'_> {
    fn peek(&self) -> u8 {
        self.text.as_bytes().get(self.at).copied().unwrap_or(0)
    }

    /// The next byte that is not space, and past it.
    fn next(&mut self) -> u8 {
        self.space();
        let byte = self.peek();
        self.at += 1;
        byte
    }

    fn space(&mut self) {
        while self.peek().is_ascii_whitespace() {
            self.line += usize::from(self.peek() == b'\n');
            self.at += 1;
        }
    }

    /// Everything up to the first byte `ends` names.
    fn until(&mut self, ends: impl Fn(u8) -> bool) -> &str {
        let start = self.at;
        while self.at < self.text.len() && !ends(self.peek()) {
            self.at += 1;
        }
        &self.text[start..self.at]
    }

    fn string(&mut self) -> String {
        let start = self.at;
        self.at += 1;
        while self.peek() != b'"' {
            self.at += if self.peek() == b'\\' { 2 } else { 1 };
        }
        self.at += 1;
        serde_json::from_str(&self.text[start..self.at]).unwrap_or_default()
    }

    fn node(&mut self) -> Node {
        self.space();
        let line = self.line;
        let value = match self.peek() {
            b'"' => Json::Text(self.string()),
            b'{' => {
                self.at += 1;
                let mut entries = Vec::new();
                self.space();
                if self.peek() == b'}' {
                    self.at += 1;
                } else {
                    loop {
                        self.space();
                        let line = self.line;
                        let key = self.string();
                        self.next();
                        let node = self.node();
                        entries.push(Entry { key, line, node });
                        if self.next() == b'}' {
                            break;
                        }
                    }
                }
                Json::Object(entries)
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.peek() == b']' {
                    self.at += 1;
                } else {
                    loop {
                        items.push(self.node());
                        if self.next() == b']' {
                            break;
                        }
                    }
                }
                Json::List(items)
            }
            _ => {
                let word = self
                    .until(|byte| byte.is_ascii_whitespace() || matches!(byte, b',' | b'}' | b']'));
                match word {
                    "null" => Json::Word("null"),
                    "true" => Json::Word("true"),
                    "false" => Json::Word("false"),
                    number => Json::Number(number.parse().unwrap_or(f64::NAN)),
                }
            }
        };
        Node { line, value }
    }
}

impl Node {
    /// The value in short, for a message.
    pub fn shown(&self) -> String {
        match &self.value {
            Json::Word(word) => (*word).to_owned(),
            Json::Number(number) => number.to_string(),
            Json::Text(text) => format!("{text:?}"),
            Json::List(_) => "a list".to_owned(),
            Json::Object(_) => "an object".to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_and_value_has_its_line() {
        let text =
            "{\n  \"a\": [1,\n   \"x\\\"}\\u00e9\"], \"b\": {},\n\n  \"c\"\n: { \"d\": -1.5e1 }\n}";
        let Json::Object(top) = parse(text).unwrap().value else {
            panic!("an object");
        };
        let lines: Vec<(&str, usize, usize)> = top
            .iter()
            .map(|entry| (entry.key.as_str(), entry.line, entry.node.line))
            .collect();
        assert_eq!(lines, [("a", 2, 2), ("b", 3, 3), ("c", 5, 6)]);
        let Json::List(items) = &top[0].node.value else {
            panic!("a list");
        };
        assert_eq!(items[1].line, 3);
        assert_eq!(items[1].shown(), "\"x\\\"}é\"");
        let Json::Object(last) = &top[2].node.value else {
            panic!("an object");
        };
        assert_eq!(last[0].node.shown(), "-15");
    }

    #[test]
    fn what_is_not_json_is_said_with_its_line_and_what_to_do() {
        for (text, at, said) in [
            ("{\n\"a\": 1,\n}", 2, "a comma stands before }; take it out"),
            ("{\"a\": [1,\n\n]}", 1, "a comma stands before ]"),
            ("{\n\"a\": 1, // note\n\"b\": 2 }", 2, "no comments"),
            ("// note\n{}", 1, "no comments"),
            (
                "{\n\"a\": 1\n\"b\": 2 }",
                2,
                "a comma is missing after this",
            ),
            ("{\n'a': 1}", 2, "double quotes"),
            ("{\na: 1}", 2, "double quotes"),
            ("{ \"a\": #2563eb }", 1, "a color stands in double quotes"),
            ("", 1, "the file is empty; write {"),
            ("{\n\"a\": 1\n", 2, "ends too early"),
            ("{} x", 1, "not JSON: "),
        ] {
            let (line, why) = parse(text).unwrap_err();
            assert_eq!(line, at, "{text:?}: {why}");
            assert!(why.contains(said), "{text:?}: {why}");
        }
        assert!(parse("\u{feff}{}").is_ok());
        let deep = "[".repeat(20_000) + &"]".repeat(20_000);
        assert!(parse(&deep).unwrap_err().1.contains("too deep"));
    }
}
