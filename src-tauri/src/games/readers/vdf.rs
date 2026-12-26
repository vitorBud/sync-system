//! Leitor do formato de texto da Valve (`.vdf` e `.acf`): chaves com um texto ou com um bloco.

/// Aninhamento e chaves que um arquivo da Steam nunca chega perto de ter.
const MAX_DEPTH: usize = 24;
const MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Default, PartialEq)]
pub(super) struct Block(Vec<(String, Value)>);

#[derive(Debug, PartialEq)]
enum Value {
    Text(String),
    Block(Block),
}

impl Block {
    pub(super) fn text(&self, key: &str) -> Option<&str> {
        self.0.iter().find_map(|(name, value)| match value {
            Value::Text(text) if name.eq_ignore_ascii_case(key) => Some(text.trim()),
            _ => None,
        })
    }

    pub(super) fn number<T: std::str::FromStr>(&self, key: &str) -> Option<T> {
        self.text(key)?.parse().ok()
    }

    pub(super) fn block(&self, key: &str) -> Option<&Self> {
        self.0.iter().find_map(|(name, value)| match value {
            Value::Block(block) if name.eq_ignore_ascii_case(key) => Some(block),
            _ => None,
        })
    }

    pub(super) fn blocks(&self) -> impl Iterator<Item = &Self> {
        self.0.iter().filter_map(|(_, value)| match value {
            Value::Block(block) => Some(block),
            Value::Text(_) => None,
        })
    }
}

enum Token {
    Text(String),
    Open,
    Close,
}

/// `None` num texto que termina antes da hora.
fn tokens(input: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().peekable();
    while let Some(char) = chars.next() {
        match char {
            '{' => tokens.push(Token::Open),
            '}' => tokens.push(Token::Close),
            '"' => {
                let mut text = String::new();
                loop {
                    match chars.next()? {
                        '"' => break,
                        '\\' => text.push(match chars.next()? {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        }),
                        other => text.push(other),
                    }
                }
                tokens.push(Token::Text(text));
            }
            '/' if chars.peek() == Some(&'/') => {
                chars.by_ref().find(|char| *char == '\n');
            }
            _ => {}
        }
    }
    (tokens.len() <= MAX_ENTRIES).then_some(tokens)
}

/// `None` quando o arquivo está cortado ou não tem esse formato.
pub(super) fn parse(input: &str) -> Option<Block> {
    let mut stack = vec![Block::default()];
    let mut names = Vec::new();
    let mut key = None;
    for token in tokens(input)? {
        match (token, key.take()) {
            (Token::Text(text), None) => key = Some(text),
            (Token::Text(text), Some(name)) => stack.last_mut()?.0.push((name, Value::Text(text))),
            (Token::Open, Some(name)) if stack.len() < MAX_DEPTH => {
                names.push(name);
                stack.push(Block::default());
            }
            (Token::Close, None) => {
                let block = stack.pop()?;
                stack
                    .last_mut()?
                    .0
                    .push((names.pop()?, Value::Block(block)));
            }
            _ => return None,
        }
    }
    let root = stack.pop()?;
    (stack.is_empty() && key.is_none()).then_some(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_key_never_replaces_the_one_above_it() {
        let block = parse(
            "// comentário\n\"AppState\"\n{\n\t\"name\"\t\t\"De fora\"\n\t\"UserConfig\"\n\t{\n\t\t\"name\"\t\t\"De dentro\"\n\t}\n\t\"Size\" \"12\"\n}",
        )
        .unwrap();
        let app = block.block("appstate").unwrap();
        assert_eq!(app.text("NAME"), Some("De fora"));
        assert_eq!(app.number::<u64>("size"), Some(12));
        assert_eq!(app.blocks().count(), 1);
        assert_eq!(
            app.block("UserConfig").unwrap().text("name"),
            Some("De dentro")
        );
    }

    #[test]
    fn a_file_cut_in_the_middle_is_not_half_read() {
        for text in [
            "\"a\" { \"b\" \"c\"",
            "\"a\" { \"b\" \"c",
            "\"a\" { \"b\" }",
            "}",
            "\"a\"",
            "{ }",
        ] {
            assert!(parse(text).is_none(), "{text}");
        }
        assert!(parse(&"\"a\" {".repeat(200)).is_none());
        assert_eq!(parse(""), Some(Block::default()));
    }
}
