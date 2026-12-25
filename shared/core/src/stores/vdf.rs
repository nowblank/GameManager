//! Reads Steam's simple text files.

#[derive(Debug, Default, PartialEq)]
pub struct Vdf {
    pub value: Option<String>,
    pub children: Vec<(String, Vdf)>,
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        self.children.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)).map(|(_, v)| v)
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key)?.value.as_deref()
    }

    /// `None` when the text is nested deeper than any real file.
    pub fn parse(text: &str) -> Option<Vdf> {
        block(&mut Tokens { rest: text }, 0)
    }
}

struct Tokens<'a> {
    rest: &'a str,
}

enum Token {
    Open,
    Close,
    Text(String),
}

impl Iterator for Tokens<'_> {
    type Item = Token;

    fn next(&mut self) -> Option<Token> {
        loop {
            self.rest = self.rest.trim_start();
            if !self.rest.starts_with("//") {
                break;
            }
            self.rest = self.rest.split_once('\n').map_or("", |(_, r)| r);
        }
        let mut chars = self.rest.char_indices();
        let (_, first) = chars.next()?;
        match first {
            '{' | '}' => {
                self.rest = &self.rest[1..];
                Some(if first == '{' { Token::Open } else { Token::Close })
            }
            '"' => {
                let mut out = String::new();
                while let Some((i, c)) = chars.next() {
                    match c {
                        '"' => {
                            self.rest = &self.rest[i + 1..];
                            return Some(Token::Text(out));
                        }
                        '\\' => match chars.clone().next().map(|(_, n)| n) {
                            Some(n @ ('\\' | '"' | 'n' | 't')) => {
                                chars.next();
                                out.push(match n {
                                    'n' => '\n',
                                    't' => '\t',
                                    other => other,
                                });
                            }
                            _ => out.push('\\'),
                        },
                        _ => out.push(c),
                    }
                }
                self.rest = "";
                Some(Token::Text(out))
            }
            _ => {
                let end = self.rest.find(|c: char| c.is_whitespace() || matches!(c, '{' | '}' | '"')).unwrap_or(self.rest.len());
                let (word, rest) = self.rest.split_at(end);
                self.rest = rest;
                Some(Token::Text(word.to_owned()))
            }
        }
    }
}

fn block(tokens: &mut Tokens, depth: usize) -> Option<Vdf> {
    if depth > 64 {
        return None;
    }
    let mut node = Vdf::default();
    while let Some(Token::Text(key)) = tokens.next() {
        let child = match tokens.next() {
            Some(Token::Open) => block(tokens, depth + 1)?,
            Some(Token::Text(value)) => Vdf { value: Some(value), children: vec![] },
            _ => break,
        };
        node.children.push((key, child));
    }
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_nested_quoted_and_commented_text() {
        let v = Vdf::parse("// hi\n\"A\" { \"path\" \"C:\\\\Games \\\"x\\\"\" plain word \"in\" { \"1\" \"2\" } }").unwrap();
        let a = v.get("a").unwrap();
        assert_eq!(a.text("PATH"), Some("C:\\Games \"x\""));
        assert_eq!(a.text("plain"), Some("word"));
        assert_eq!(a.get("in").unwrap().text("1"), Some("2"));
    }

    #[test]
    fn broken_text_ends_quietly() {
        assert!(Vdf::parse("\"a\" \"b").is_some());
        assert!(Vdf::parse("{{{ x").is_some());
        assert!(Vdf::parse(&"a {".repeat(100)).is_none());
    }
}
