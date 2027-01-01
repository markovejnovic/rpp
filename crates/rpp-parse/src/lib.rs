use std::fmt::Display;

use rpp_common::TaggedStringView;
use rpp_lex;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TokenKind {
    /// @intrinsic(...)
    At,
    /// main
    Ident,
    /// 1e3, 10, 1.3, 1'300
    LitNum,
    /// "bleh",
    LitStr,
    /// ;
    Semicolon,
    /// `+`, `==`, `->`, `:`
    Op,
    /// `///`
    Doc,
    /// ,
    Comma,
    /// //
    Comment,
}

#[derive(Debug, Clone, Copy, Error)]
#[error("the given token kind is a delimiter")]
pub struct TokenKindIsDelimiter;

impl TryFrom<rpp_lex::TokenKind> for TokenKind {
    type Error = TokenKindIsDelimiter;

    fn try_from(value: rpp_lex::TokenKind) -> Result<Self, Self::Error> {
        use rpp_lex::TokenKind;

        match value {
            TokenKind::At => Ok(Self::At),
            TokenKind::Ident => Ok(Self::Ident),
            TokenKind::LitNum => Ok(Self::LitNum),
            TokenKind::LitStr => Ok(Self::LitStr),
            TokenKind::Semicolon => Ok(Self::Semicolon),
            TokenKind::Comma => Ok(Self::Comma),
            TokenKind::Op => Ok(Self::Op),
            TokenKind::Doc => Ok(Self::Doc),
            TokenKind::Comment => Ok(Self::Comment),

            TokenKind::LParen
            | TokenKind::RParen
            | TokenKind::LBracket
            | TokenKind::RBracket
            | TokenKind::LBrace
            | TokenKind::RBrace => Err(TokenKindIsDelimiter),
        }
    }
}

pub type Token = TaggedStringView<TokenKind>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Delimiter {
    Paren,
    Bracket,
    Brace,
}

impl Display for Delimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", match self {
            Delimiter::Paren => "()",
            Delimiter::Bracket => "[]",
            Delimiter::Brace => "{}",
        })
    }
}

#[derive(Debug, Clone, Copy, Error)]
#[error("the given token kind is not a delimiter")]
pub struct TokenKindIsNotDelimiter;

impl TryFrom<rpp_lex::TokenKind> for Delimiter {
    type Error = TokenKindIsNotDelimiter;

    fn try_from(value: rpp_lex::TokenKind) -> Result<Self, Self::Error> {
        use rpp_lex::TokenKind;

        match value {
            TokenKind::LParen | TokenKind::RParen => Ok(Delimiter::Paren),
            TokenKind::LBracket | TokenKind::RBracket => {
                Ok(Delimiter::Bracket)
            },
            TokenKind::LBrace | TokenKind::RBrace => Ok(Delimiter::Brace),

            _ => Err(TokenKindIsNotDelimiter),
        }
    }
}

pub type Group = TaggedStringView<Delimiter>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TokenTree {
    Token(Token),
    Group(GroupFrame),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupFrame {
    pub group: Group,
    pub token_stream: Vec<TokenTree>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Parser {
    buf: Vec<TokenTree>,
    stack: Vec<GroupFrame>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ParsingError {
    #[error("missing closing delimiter for {}", .0)]
    Unclosed(Delimiter),
    #[error("delimiter {} closed, but never open", .0)]
    UnexpectedClose(Delimiter),
    #[error("mismatched delimiter {}", .0)]
    Mismatch(Delimiter),
}

impl Parser {
    const DEFAULT_TOKEN_RES_SIZE_BYTES: usize = 4 * 1024;
    const UNCLOSED_GROUP_SENTINEL: usize = usize::MAX;

    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(
                Self::DEFAULT_TOKEN_RES_SIZE_BYTES / size_of::<TokenTree>(),
            ),
            stack: Vec::new(),
        }
    }

    pub fn parse(
        mut self,
        input: &[rpp_lex::Token],
    ) -> Result<Vec<TokenTree>, ParsingError> {
        use rpp_lex::TokenKind;

        for token in input {
            match token.tag {
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace => self.open_frame(token),
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => self.close_frame(token)?,
                _ => {
                    let tree = TokenTree::Token(Token {
                        start: token.start,
                        len: token.len,
                        tag: token
                            .tag
                            .try_into()
                            .expect("group token was not handled as such"),
                    });

                    match self.stack.last_mut() {
                        Some(top) => top.token_stream.push(tree),
                        None => self.buf.push(tree),
                    };
                },
            }
        }

        if let Some(frame) = self.stack.last() {
            return Err(ParsingError::Unclosed(frame.group.tag));
        }

        Ok(self.buf)
    }

    fn open_frame(&mut self, token: &rpp_lex::Token) {
        self.stack.push(GroupFrame {
            group: TaggedStringView {
                tag: token
                    .tag
                    .try_into()
                    .expect("open_frame not called on group token"),
                start: token.start,
                // We use this sentinel until we find a matching parenthesis.
                //
                // In theory, the sentinels should never survive, since they
                // will get patched in close_frame.
                len: Self::UNCLOSED_GROUP_SENTINEL,
            },
            token_stream: Vec::new(),
        })
    }

    fn close_frame(
        &mut self,
        token: &rpp_lex::Token,
    ) -> Result<(), ParsingError> {
        let delimiter: Delimiter = token
            .tag
            .try_into()
            .expect("close_frame not called on group token");

        let mut frame = self
            .stack
            .pop()
            .ok_or(ParsingError::UnexpectedClose(delimiter))?;

        if frame.group.tag != delimiter {
            return Err(ParsingError::Mismatch(delimiter));
        }

        frame.group.end_mut().set(token.end());

        let group_tree = TokenTree::Group(frame);
        match self.stack.last_mut() {
            Some(top) => top.token_stream.push(group_tree),
            None => self.buf.push(group_tree),
        };

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use rpp_lex::Lexer;
    use rstest::rstest;

    use super::*;

    fn parse(source: &str) -> Result<Vec<TokenTree>, ParsingError> {
        let tokens = Lexer::new().tokenize(source).expect("test sources lex");
        Parser::new().parse(&tokens)
    }

    const fn token(tag: TokenKind, start: usize, len: usize) -> TokenTree {
        TokenTree::Token(Token { start, len, tag })
    }

    const fn group(
        tag: Delimiter,
        start: usize,
        len: usize,
        token_stream: Vec<TokenTree>,
    ) -> TokenTree {
        TokenTree::Group(GroupFrame {
            group: Group { start, len, tag },
            token_stream,
        })
    }

    #[rstest]
    #[case::no_groups("f;", vec![
        token(TokenKind::Ident, 0, 1),
        token(TokenKind::Semicolon, 1, 1),
    ])]
    #[case::siblings("() {}", vec![
        group(Delimiter::Paren, 0, 2, vec![]),
        group(Delimiter::Brace, 3, 2, vec![]),
    ])]
    #[case::nested("([0]x)", vec![
        group(Delimiter::Paren, 0, 6, vec![
            group(Delimiter::Bracket, 1, 3, vec![
                token(TokenKind::LitNum, 2, 1),
            ]),
            token(TokenKind::Ident, 4, 1),
        ]),
    ])]
    fn groups_nest_and_span_both_delimiters(
        #[case] source: &str,
        #[case] expected: Vec<TokenTree>,
    ) {
        assert_eq!(parse(source), Ok(expected));
    }

    #[rstest]
    #[case::unclosed("(a", ParsingError::Unclosed(Delimiter::Paren))]
    #[case::unopened("a)", ParsingError::UnexpectedClose(Delimiter::Paren))]
    #[case::mismatched("(a]", ParsingError::Mismatch(Delimiter::Bracket))]
    fn unbalanced_delimiters_are_an_error(
        #[case] source: &str,
        #[case] expected: ParsingError,
    ) {
        assert_eq!(parse(source), Err(expected));
    }
}
