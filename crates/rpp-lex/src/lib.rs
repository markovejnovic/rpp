use thiserror;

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
    /// :
    Colon,
    /// .
    Dot,
    /// =
    Equals,
    /// ->
    Arrow,
    /// `///`
    Doc,
    /// `//`
    Comment,
}

type OffsetType = u32;
type LenType = u32;

#[derive(Debug, Clone, Copy)]
pub struct Token {
    pub start: OffsetType,
    pub len: LenType,
    pub kind: TokenKind,
}

impl Token {
    pub const fn end(&self) -> usize {
        self.start as usize + self.len as usize
    }
}

#[derive(Debug, Clone, Copy, thiserror::Error)]
pub enum ErrorKind {
    #[error("the given file is too long")]
    FileTooLong,
    #[error("the string given here is unterminated")]
    UnterminatedString,
}

#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("unexpected error {}:{}: {}", start, len, kind)]
pub struct Error {
    pub start: OffsetType,
    pub len: LenType,
    pub kind: ErrorKind,
}

impl Error {
    pub const fn end(&self) -> usize {
        self.start as usize + self.len as usize
    }
}

#[derive(Debug)]
pub struct Tokenizer {
    cursor: LenType,
    buf: Vec<Token>,
}

impl Tokenizer {
    const DEFAULT_TOKEN_RES_SIZE_BYTES: usize = 4 * 1024;

    pub fn new() -> Self {
        Self {
            cursor: 0,
            buf: Vec::with_capacity(
                Self::DEFAULT_TOKEN_RES_SIZE_BYTES / size_of::<Token>()
            ),
        }
    }

    pub fn tokenize(mut self, input: &str) -> Result<Vec<Token>, Error> {
        if input.len() > LenType::MAX as usize {
            self.error(ErrorKind::FileTooLong, 0)?;
        }

        let mut chars = input.char_indices().peekable();
        while let Some((start, c)) = chars.next() {
            self.cursor = start as OffsetType;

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
                '+' | '$' | '^' => TokenKind::Ident,
                '<' | '>' | '!' => {
                    chars.next_if(|&(_, c)| c == '=');
                    TokenKind::Ident
                },
                '=' => {
                    if chars.next_if(|&(_, c)| c == '=').is_some() {
                        TokenKind::Ident
                    } else {
                        TokenKind::Equals
                    }
                },
                '-' if matches!(chars.peek(), Some((_, '>'))) => {
                    chars.next();
                    TokenKind::Arrow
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
                ':' => TokenKind::Colon,
                '.' => TokenKind::Dot,
                _ => todo!(),
            };

            let end = chars.peek().map_or(input.len(), |&(i, _)| i);
            self.buf.push(Token {
                start: self.cursor,
                len: (end - start) as LenType,
                kind,
            });
        }

        Ok(self.buf)
    }

    fn error(&self, kind: ErrorKind, len: LenType) -> Result<!, Error> {
        Err(Error {
            start: self.cursor,
            kind,
            len,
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
    #[case::ident("main[1:2]", vec![TokenKind::Ident, TokenKind::LBracket, TokenKind::LitNum, TokenKind::Colon, TokenKind::LitNum, TokenKind::RBracket])]
    #[case::ident("1e3", vec![TokenKind::LitNum])]
    fn test_ok(#[case] input: &str, #[case] expected: Vec<TokenKind>) {
        assert!(
            Tokenizer::new().tokenize(input).expect("must not fail").iter().map(|t| t.kind).eq(expected));
    }
}
