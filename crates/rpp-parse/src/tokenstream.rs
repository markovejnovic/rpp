use std::fmt::Display;

use rpp_common::TaggedStr;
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

pub type Token<'src> = TaggedStr<'src, TokenKind>;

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

pub type Group<'src> = TaggedStr<'src, Delimiter>;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TokenTree<'src> {
    Token(Token<'src>),
    Group(GroupFrame<'src>),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GroupFrame<'src> {
    pub group: Group<'src>,
    pub token_stream: Vec<TokenTree<'src>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Parser<'src> {
    buf: Vec<TokenTree<'src>>,
    stack: Vec<GroupFrame<'src>>,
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

impl<'src> Parser<'src> {
    const DEFAULT_TOKEN_RES_SIZE_BYTES: usize = 4 * 1024;

    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(
                Self::DEFAULT_TOKEN_RES_SIZE_BYTES
                    / size_of::<TokenTree<'_>>(),
            ),
            stack: Vec::new(),
        }
    }

    /// Matches the delimiters in `input`, nesting what they enclose.
    ///
    /// Panics if `input` was not lexed from `source`, since the text of a
    /// group is cut out of `source`.
    pub fn parse(
        mut self,
        source: &'src str,
        input: &[rpp_lex::Token<'src>],
    ) -> Result<Vec<TokenTree<'src>>, ParsingError> {
        use rpp_lex::TokenKind;

        for token in input {
            match token.tag {
                TokenKind::LParen
                | TokenKind::LBracket
                | TokenKind::LBrace => self.open_frame(token),
                TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::RBrace => self.close_frame(source, token)?,
                _ => {
                    let tree = TokenTree::Token(Token {
                        str: token.str,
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

    fn open_frame(&mut self, token: &rpp_lex::Token<'src>) {
        self.stack.push(GroupFrame {
            group: Group {
                // Just the opening delimiter, until close_frame widens it.
                str: token.str,
                tag: token
                    .tag
                    .try_into()
                    .expect("open_frame not called on group token"),
            },
            token_stream: Vec::new(),
        })
    }

    fn close_frame(
        &mut self,
        source: &'src str,
        token: &rpp_lex::Token<'src>,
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

        let range_of = |str| {
            source
                .substr_range(str)
                .expect("tokens are lexed from source")
        };
        frame.group.str =
            &source[range_of(frame.group.str).start..range_of(token.str).end];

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

    fn parse(source: &str) -> Result<Vec<TokenTree<'_>>, ParsingError> {
        let tokens = Lexer::new().tokenize(source).expect("test sources lex");
        Parser::new().parse(source, &tokens)
    }

    const fn token(tag: TokenKind, str: &str) -> TokenTree<'_> {
        TokenTree::Token(Token { str, tag })
    }

    const fn group<'src>(
        tag: Delimiter,
        str: &'src str,
        token_stream: Vec<TokenTree<'src>>,
    ) -> TokenTree<'src> {
        TokenTree::Group(GroupFrame {
            group: Group { str, tag },
            token_stream,
        })
    }

    #[rstest]
    #[case::no_groups("f;", vec![
        token(TokenKind::Ident, "f"),
        token(TokenKind::Semicolon, ";"),
    ])]
    #[case::siblings("() {}", vec![
        group(Delimiter::Paren, "()", vec![]),
        group(Delimiter::Brace, "{}", vec![]),
    ])]
    #[case::nested("([0]x)", vec![
        group(Delimiter::Paren, "([0]x)", vec![
            group(Delimiter::Bracket, "[0]", vec![
                token(TokenKind::LitNum, "0"),
            ]),
            token(TokenKind::Ident, "x"),
        ]),
    ])]
    fn groups_nest_and_span_both_delimiters(
        #[case] source: &str,
        #[case] expected: Vec<TokenTree<'_>>,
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
