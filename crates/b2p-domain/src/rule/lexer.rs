//! First stage of the Rule parser: text to tokens.

use super::RuleError;

/// A token kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    LParen,
    RParen,
    Eq,
    Ne,
    Tilde,
    /// A bare word: keyword or field name.
    Word(String),
    /// A quoted string, escapes already resolved.
    Str(String),
    End,
}

/// A token and where it starts (1-based column, counted in characters).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub kind: Kind,
    pub column: usize,
}

/// Split `input` into tokens; the last one is always [`Kind::End`].
pub(super) fn lex(input: &str) -> Result<Vec<Token>, RuleError> {
    let mut tokens = Vec::new();
    let mut chars = input.chars().enumerate().peekable();
    while let Some((i, c)) = chars.next() {
        let column = i + 1;
        let kind = match c {
            c if c.is_whitespace() => continue,
            '(' => Kind::LParen,
            ')' => Kind::RParen,
            '=' => Kind::Eq,
            '~' => {
                chars.next_if(|(_, n)| *n == '=');
                Kind::Tilde
            }
            '&' => {
                chars.next_if(|(_, n)| *n == '&');
                Kind::Word("and".into())
            }
            '|' => {
                chars.next_if(|(_, n)| *n == '|');
                Kind::Word("or".into())
            }
            '!' => {
                if chars.next_if(|(_, n)| *n == '=').is_some() {
                    Kind::Ne
                } else {
                    return Err(RuleError::new(
                        column,
                        "expected `=` after `!` (the operator is `!=`)",
                    ));
                }
            }
            '"' => Kind::Str(lex_string(&mut chars, column)?),
            c if c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | '^' | '*' | '?' | ':') =>
            {
                let mut word = String::from(c);
                while let Some((_, n)) = chars.next_if(|(_, n)| {
                    n.is_ascii_alphanumeric()
                        || matches!(n, '_' | '-' | '.' | '^' | '*' | '?' | ':')
                }) {
                    word.push(n);
                }
                Kind::Word(word)
            }
            other => {
                return Err(RuleError::new(
                    column,
                    format!("unexpected character `{other}`"),
                ));
            }
        };
        tokens.push(Token { kind, column });
    }
    tokens.push(Token {
        kind: Kind::End,
        column: input.chars().count() + 1,
    });
    Ok(tokens)
}

/// Read a string after its opening quote. A backslash escapes only `"` and
/// `\`; elsewhere it is kept, so regexes like `"\d+"` read naturally.
fn lex_string(
    chars: &mut std::iter::Peekable<std::iter::Enumerate<std::str::Chars<'_>>>,
    start: usize,
) -> Result<String, RuleError> {
    let mut out = String::new();
    while let Some((_, c)) = chars.next() {
        match c {
            '"' => return Ok(out),
            '\\' => match chars.next_if(|(_, n)| matches!(n, '"' | '\\')) {
                Some((_, escaped)) => out.push(escaped),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    Err(RuleError::new(
        start,
        "unterminated string (missing closing `\"`)",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(input: &str) -> Vec<Kind> {
        lex(input).unwrap().into_iter().map(|t| t.kind).collect()
    }

    #[test]
    fn splits_operators_words_and_strings() {
        assert_eq!(
            kinds(r#"a != "b" ~ (c)=d"#),
            vec![
                Kind::Word("a".into()),
                Kind::Ne,
                Kind::Str("b".into()),
                Kind::Tilde,
                Kind::LParen,
                Kind::Word("c".into()),
                Kind::RParen,
                Kind::Eq,
                Kind::Word("d".into()),
                Kind::End,
            ]
        );
    }

    #[test]
    fn backslash_escapes_only_quote_and_backslash() {
        assert_eq!(
            kinds(r#""a\"b\\c\d""#),
            vec![Kind::Str("a\"b\\c\\d".into()), Kind::End]
        );
    }

    #[test]
    fn columns_count_characters_not_bytes() {
        let tokens = lex(r#""é" x"#).unwrap();
        assert_eq!(tokens[1].column, 5);
    }

    #[test]
    fn errors_carry_the_column() {
        assert_eq!(lex("a ! b").unwrap_err().column(), 3);
        assert_eq!(lex("a $").unwrap_err().column(), 3);
        assert_eq!(lex(r#"a "oops"#).unwrap_err().column(), 3);
    }
}
