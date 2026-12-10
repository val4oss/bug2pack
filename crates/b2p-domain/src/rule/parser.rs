//! Second stage of the Rule parser: tokens to [`Rule`].

use super::lexer::{Kind, Token, lex};
use super::{Field, Pattern, Rule, RuleError, SetField, Test};
use crate::{BugId, Cve, Package, Tracker};

/// How deep parentheses and `not` may nest. Bounds the recursion so that a
/// hostile or broken config cannot overflow the stack.
const MAX_DEPTH: usize = 32;

pub(super) fn parse(input: &str) -> Result<Rule, RuleError> {
    let mut parser = Parser {
        tokens: lex(input)?,
        pos: 0,
        depth: 0,
    };
    let rule = parser.or()?;
    match parser.peek().kind {
        Kind::End => Ok(rule),
        _ => Err(parser.unexpected("`and`, `or` or the end of the rule")),
    }
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,
}

/// Name a token for an error message.
fn describe(kind: &Kind) -> String {
    match kind {
        Kind::LParen => "`(`".into(),
        Kind::RParen => "`)`".into(),
        Kind::Eq => "`=`".into(),
        Kind::Ne => "`!=`".into(),
        Kind::Tilde => "`~`".into(),
        Kind::Word(w) => format!("`{w}`"),
        Kind::Str(_) => "a string".into(),
        Kind::End => "the end of the rule".into(),
    }
}

impl Parser {
    fn peek(&self) -> &Token {
        // `lex` always ends with `End` and `next` never moves past it.
        &self.tokens[self.pos.min(self.tokens.len() - 1)]
    }

    fn next(&mut self) -> Token {
        let token = self.peek().clone();
        if !matches!(token.kind, Kind::End) {
            self.pos += 1;
        }
        token
    }

    /// Is the next token the keyword `word` (any case)?
    fn at_keyword(&self, word: &str) -> bool {
        let Kind::Word(w) = &self.peek().kind else {
            return false;
        };
        w.eq_ignore_ascii_case(word)
    }

    fn unexpected(&self, expected: &str) -> RuleError {
        let token = self.peek();
        RuleError::new(
            token.column,
            format!("expected {expected}, found {}", describe(&token.kind)),
        )
    }

    fn enter(&mut self) -> Result<(), RuleError> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(RuleError::new(
                self.peek().column,
                format!("rule nested deeper than {MAX_DEPTH} levels"),
            ));
        }
        Ok(())
    }

    fn or(&mut self) -> Result<Rule, RuleError> {
        let mut terms = vec![self.and()?];
        while self.at_keyword("or") {
            self.next();
            terms.push(self.and()?);
        }
        Ok(if terms.len() == 1 {
            terms.remove(0)
        } else {
            Rule::Or(terms)
        })
    }

    fn and(&mut self) -> Result<Rule, RuleError> {
        let mut terms = vec![self.not()?];
        while self.at_keyword("and") {
            self.next();
            terms.push(self.not()?);
        }
        Ok(if terms.len() == 1 {
            terms.remove(0)
        } else {
            Rule::And(terms)
        })
    }

    fn not(&mut self) -> Result<Rule, RuleError> {
        if self.at_keyword("not") {
            self.next();
            self.enter()?;
            let inner = self.not()?;
            self.depth -= 1;
            return Ok(Rule::Not(Box::new(inner)));
        }
        self.atom()
    }

    fn atom(&mut self) -> Result<Rule, RuleError> {
        const EXPECTED: &str =
            "a condition (a field name, `open`, `closed`, `not` or `(`)";
        let token = self.peek().clone();
        match token.kind {
            Kind::LParen => {
                self.next();
                self.enter()?;
                let inner = self.or()?;
                if !matches!(self.peek().kind, Kind::RParen) {
                    return Err(self.unexpected("`)`"));
                }
                self.next();
                self.depth -= 1;
                Ok(inner)
            }
            Kind::Word(word) => {
                let lower = word.to_ascii_lowercase();
                self.next();
                match lower.as_str() {
                    "open" => Ok(Rule::Open),
                    "closed" => Ok(Rule::Closed),
                    _ => {
                        if let Some(field) = Field::from_name(&lower) {
                            self.comparison(field, &word)
                        } else if let Some(field) = SetField::from_name(&lower)
                        {
                            self.set_condition(field, &word)
                        } else {
                            Err(RuleError::new(
                                token.column,
                                format!(
                                    "expected {EXPECTED}, found `{word}` \
                                     (unknown field)"
                                ),
                            ))
                        }
                    }
                }
            }
            _ => Err(self.unexpected(EXPECTED)),
        }
    }

    /// Read a string or word value.
    fn string(&mut self) -> Result<(String, usize), RuleError> {
        let token = self.peek().clone();
        match token.kind {
            Kind::Str(s) => {
                self.next();
                Ok((s, token.column))
            }
            Kind::Word(w) => {
                self.next();
                Ok((w, token.column))
            }
            _ => Err(self.unexpected("a value")),
        }
    }

    fn comparison(
        &mut self,
        field: Field,
        name: &str,
    ) -> Result<Rule, RuleError> {
        let op = self.next();
        if !matches!(op.kind, Kind::Eq | Kind::Ne | Kind::Tilde) {
            return Err(RuleError::new(
                op.column,
                format!(
                    "expected `=`, `!=` or `~` after `{name}`, found {}",
                    describe(&op.kind)
                ),
            ));
        }
        let (value, column) = self.string()?;
        let test = match op.kind {
            Kind::Tilde => {
                let pat = Pattern::new(&value).map_err(|e| {
                    RuleError::new(
                        column,
                        format!("invalid regular expression: {e}"),
                    )
                })?;
                Test::Matches(pat)
            }
            kind => {
                let value = if field == Field::Id {
                    BugId::parse_with_default(&value, Tracker::Bugzilla)
                        .map(|id| id.to_string())
                        .map_err(|e| RuleError::new(column, e.to_string()))?
                } else {
                    value
                };
                if kind == Kind::Eq {
                    Test::Equals(value)
                } else {
                    Test::NotEquals(value)
                }
            }
        };
        Ok(Rule::Compare { field, test })
    }

    fn set_condition(
        &mut self,
        field: SetField,
        name: &str,
    ) -> Result<Rule, RuleError> {
        let op = self.peek().clone();
        match op.kind {
            Kind::Word(ref w) if w.eq_ignore_ascii_case("has") => {
                self.next();
                let (value, column) = self.string()?;
                let value = self.normalise_set_value(field, &value, column)?;
                Ok(Rule::Has { field, value })
            }
            Kind::Eq => {
                self.next();
                let (value, column) = self.string()?;
                if value.trim().is_empty() {
                    Ok(Rule::SetEmpty(field))
                } else {
                    let value =
                        self.normalise_set_value(field, &value, column)?;
                    Ok(Rule::Has { field, value })
                }
            }
            Kind::Ne => {
                self.next();
                let (value, column) = self.string()?;
                if value.trim().is_empty() {
                    Ok(Rule::Not(Box::new(Rule::SetEmpty(field))))
                } else {
                    let value =
                        self.normalise_set_value(field, &value, column)?;
                    Ok(Rule::Not(Box::new(Rule::Has { field, value })))
                }
            }
            Kind::Tilde => {
                self.next();
                let (value, column) = self.string()?;
                let pattern = Pattern::new(&value).map_err(|e| {
                    RuleError::new(column, format!("invalid pattern: {e}"))
                })?;
                Ok(Rule::SetMatches { field, pattern })
            }
            _ => Err(self.unexpected(&format!(
                "`=`, `!=`, `~=` or `has` after `{name}`"
            ))),
        }
    }

    fn normalise_set_value(
        &self,
        field: SetField,
        value: &str,
        column: usize,
    ) -> Result<String, RuleError> {
        match field {
            SetField::Cve => value
                .parse::<Cve>()
                .map(|c| c.to_string())
                .map_err(|e| RuleError::new(column, e.to_string())),
            SetField::Package => value
                .parse::<Package>()
                .map(|p| p.to_string())
                .map_err(|e| RuleError::new(column, e.to_string())),
            SetField::Tag | SetField::Needinfo => {
                Ok(value.trim().to_lowercase())
            }
        }
    }
}
