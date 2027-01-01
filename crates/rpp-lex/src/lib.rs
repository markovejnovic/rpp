use rpp_common::TaggedStr;
use thiserror::{self, Error};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    /// @intrinsic(...)
    At,
    /// main
    Ident,
    /// 1e3, 10, 1.3, 1'300
    LitNum,
    /// "bleh",
    LitStr,
    /// (
    LParen,
    /// )
    RParen,
    /// [
    LBracket,
    /// ]
    RBracket,
    /// {
    LBrace,
    /// }
    RBrace,
    /// ;
    Semicolon,
    /// ,
    Comma,
    /// `+`, `==`, `->`, `:`, `.`
    Op,
    /// `///`
    Doc,
    /// `//`
    Comment,
}

pub type Token<'src> = TaggedStr<'src, TokenKind>;

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum ErrorKind {
    #[error("the string given here is unterminated")]
    UnterminatedString,
}

#[derive(Debug, Clone, Copy, Error)]
#[error("unexpected error {start}:{end} {kind}")]
pub struct Error {
    kind: ErrorKind,
    start: usize,
    end: usize,
}

#[derive(Debug)]
pub struct Lexer<'src> {
    cursor: usize,
    buf: Vec<Token<'src>>,
}

impl<'src> Lexer<'src> {
    const DEFAULT_TOKEN_RES_SIZE_BYTES: usize = 4 * 1024;

    pub fn new() -> Self {
        Self {
            cursor: 0,
            buf: Vec::with_capacity(
                Self::DEFAULT_TOKEN_RES_SIZE_BYTES / size_of::<Token<'_>>()
            ),
        }
    }

    pub fn tokenize(
        mut self,
        input: &'src str,
    ) -> Result<Vec<Token<'src>>, Error> {
        let mut chars = input.char_indices().peekable();
        while let Some((start, c)) = chars.next() {
            self.cursor = start;

            let kind = match c {
                c if c.is_ascii_whitespace() => continue,
                '"' => {
                    while chars.next_if(|&(_, c)| c != '"').is_some() {}
                    if chars.next().is_none() {
                        self.error(ErrorKind::UnterminatedString, 1)?;
                    }

                    TokenKind::LitStr
                },
                '0'..='9' => {
                    while chars
                        .next_if(|&(_, c)| {
                            matches!(c, '0'..='9' | '.' | 'e' | '\'')
                        })
                        .is_some()
                    {}

                    TokenKind::LitNum
                },
                'a'..='z' | 'A'..='Z' | '_' => {
                    while chars
                        .next_if(|&(_, c)| {
                            matches!(c, 'a'..='z' | 'A'..='Z' | '0'..='9' | '_')
                        })
                        .is_some()
                    {}

                    TokenKind::Ident
                },
                '+' | '$' | '^' | ':' | '.' => TokenKind::Op,
                '<' | '>' | '!' | '=' => {
                    chars.next_if(|&(_, c)| c == '=');
                    TokenKind::Op
                },
                '-' if matches!(chars.peek(), Some((_, '>'))) => {
                    chars.next();
                    TokenKind::Op
                },
                '/' if matches!(chars.peek(), Some((_, '/'))) => {
                    chars.next();
                    let is_doc = chars.next_if(|&(_, c)| c == '/').is_some();
                    while chars.next_if(|&(_, c)| c != '\n').is_some() {}

                    if is_doc {
                        TokenKind::Doc
                    } else {
                        TokenKind::Comment
                    }
                },
                '@' => TokenKind::At,
                '(' => TokenKind::LParen,
                ')' => TokenKind::RParen,
                '[' => TokenKind::LBracket,
                ']' => TokenKind::RBracket,
                '{' => TokenKind::LBrace,
                '}' => TokenKind::RBrace,
                ';' => TokenKind::Semicolon,
                ',' => TokenKind::Comma,
                _ => todo!(),
            };

            let end = chars.peek().map_or(input.len(), |&(i, _)| i);
            self.buf.push(Token {
                str: &input[start..end],
                tag: kind,
            });
        }

        Ok(self.buf)
    }

    fn error(&self, kind: ErrorKind, len: usize) -> Result<!, Error> {
        Err(Error {
            kind,
            start: self.cursor,
            end: self.cursor + len,
        })
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use rstest::rstest;

    #[rstest]
    #[case::ident("main", vec![TokenKind::Ident])]
    #[case::ident("main()", vec![TokenKind::Ident, TokenKind::LParen, TokenKind::RParen])]
    #[case::ident("main[1:2]", vec![TokenKind::Ident, TokenKind::LBracket, TokenKind::LitNum, TokenKind::Op, TokenKind::LitNum, TokenKind::RBracket])]
    #[case::ident("1e3", vec![TokenKind::LitNum])]
    #[case::comma("a, b", vec![TokenKind::Ident, TokenKind::Comma, TokenKind::Ident])]
    fn test_ok(#[case] input: &str, #[case] expected: Vec<TokenKind>) {
        assert!(
            Lexer::new().tokenize(input).expect("must not fail").iter().map(|t| t.tag).eq(expected));
    }

    #[rstest]
    #[case::plus("+")]
    #[case::dollar("$")]
    #[case::caret("^")]
    #[case::colon(":")]
    #[case::dot(".")]
    #[case::equals("=")]
    #[case::equals_equals("==")]
    #[case::less("<")]
    #[case::less_equals("<=")]
    #[case::greater(">")]
    #[case::greater_equals(">=")]
    #[case::bang("!")]
    #[case::bang_equals("!=")]
    #[case::arrow("->")]
    fn operator_is_one_op_spanning_its_text(#[case] input: &str) {
        let tokens = Lexer::new().tokenize(input).expect("must not fail");
        assert_eq!(
            tokens,
            [Token { str: input, tag: TokenKind::Op }],
        );
    }
}
