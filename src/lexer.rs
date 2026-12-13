#[derive(Debug, Clone, PartialEq)]
pub enum Token {
    Contract,
    Literal,
    Function,
    Mapping,
    Public,
    External,
    Internal,
    Private,
    View,
    Pure,
    Payable,
    Returns,
    Memory,
    Calldata,
    Storage,
    Return,

    LeftParen,    // (
    RightParen,   // )
    LeftBrace,    // {
    RightBrace,   // }
    LeftBracket,  // [
    RightBracket, // ]
    Comma,        // ,
    Semicolon,    // ;
    Arrow,        // =>

    Identifier(String),
    Number(String),

    Type(String), // uint256, address, etc.

    Eof,
    Unknown(char),
}

pub struct Lexer {
    input: Vec<char>,
    position: usize,
    current: Option<char>,
    location: (usize, usize),
    start: (usize, usize),
}

impl Lexer {
    pub fn new(input: &str) -> Self {
        let chars: Vec<char> = input.chars().collect();
        let current = chars.first().copied();

        Lexer {
            input: chars,
            position: 0,
            current,
            location: (1, 1),
            start: (1, 1),
        }
    }

    fn advance(&mut self) {
        if self.current == Some('\n') {
            self.location = (self.location.0 + 1, 1);
        } else {
            self.location.1 += 1;
        }
        self.position += 1;
        self.current = self.input.get(self.position).copied();
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.position + 1).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(ch) = self.current {
            if ch.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn skip_line_comment(&mut self) {
        // skip '//'
        self.advance();
        self.advance();

        while let Some(ch) = self.current {
            if ch == '\n' {
                self.advance();
                break;
            }
            self.advance();
        }
    }

    fn skip_block_comment(&mut self) {
        // skip '/*'
        self.advance();
        self.advance();

        while let Some(ch) = self.current {
            if ch == '*' && self.peek() == Some('/') {
                self.advance();
                self.advance();
                break;
            }
            self.advance();
        }
    }

    fn read_identifier(&mut self) -> String {
        let mut identifier = String::new();

        while let Some(ch) = self.current {
            if ch.is_alphanumeric() || ch == '_' {
                identifier.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        identifier
    }

    fn read_number(&mut self) -> String {
        let mut number = String::new();

        while let Some(ch) = self.current {
            if ch.is_numeric() {
                number.push(ch);
                self.advance();
            } else {
                break;
            }
        }

        number
    }

    pub fn next_token(&mut self) -> Token {
        loop {
            self.skip_whitespace();

            if self.current == Some('/') {
                match self.peek() {
                    Some('/') => self.skip_line_comment(),
                    Some('*') => self.skip_block_comment(),
                    _ => break,
                }
            } else {
                break;
            }
        }

        self.start = self.location;
        let ch = match self.current {
            Some(c) => c,
            None => return Token::Eof,
        };

        match ch {
            '"' | '\'' => {
                self.advance();
                while let Some(c) = self.current {
                    self.advance();
                    if c == ch {
                        break;
                    }
                    if c == '\\' && self.current.is_some() {
                        self.advance();
                    }
                }
                Token::Literal
            }
            '(' => {
                self.advance();
                Token::LeftParen
            }
            ')' => {
                self.advance();
                Token::RightParen
            }
            '{' => {
                self.advance();
                Token::LeftBrace
            }
            '}' => {
                self.advance();
                Token::RightBrace
            }
            '[' => {
                self.advance();
                Token::LeftBracket
            }
            ']' => {
                self.advance();
                Token::RightBracket
            }
            ',' => {
                self.advance();
                Token::Comma
            }
            ';' => {
                self.advance();
                Token::Semicolon
            }
            '=' => {
                self.advance();
                if self.current == Some('>') {
                    self.advance();
                    Token::Arrow
                } else {
                    Token::Unknown('=') // we don't need anything more for now
                }
            }
            // ident must start with letter or underscore
            _ if ch.is_alphabetic() || ch == '_' => {
                let ident = self.read_identifier();

                match ident.as_str() {
                    "contract" => Token::Contract,
                    "function" => Token::Function,
                    "mapping" => Token::Mapping,
                    "external" => Token::External,
                    "public" => Token::Public,
                    "internal" => Token::Internal,
                    "private" => Token::Private,
                    "view" => Token::View,
                    "pure" => Token::Pure,
                    "payable" => Token::Payable,
                    "returns" => Token::Returns,
                    "memory" => Token::Memory,
                    "calldata" => Token::Calldata,
                    "storage" => Token::Storage,
                    "return" => Token::Return,

                    // types
                    s if matches!(s, "address" | "bool" | "string")
                        || ["uint", "int", "bytes"].iter().any(|prefix| {
                            s.strip_prefix(prefix)
                                .is_some_and(|suffix| suffix.bytes().all(|b| b.is_ascii_digit()))
                        }) =>
                    {
                        Token::Type(ident)
                    }

                    _ => Token::Identifier(ident),
                }
            }

            _ if ch.is_numeric() => Token::Number(self.read_number()),

            _ => {
                self.advance();
                Token::Unknown(ch)
            }
        }
    }

    pub fn tokenize(&mut self) -> Vec<Token> {
        self.tokenize_with_positions(|_| {})
    }

    pub(crate) fn tokenize_with_positions(
        &mut self,
        mut record: impl FnMut((usize, usize)),
    ) -> Vec<Token> {
        let mut tokens = Vec::new();
        loop {
            let token = self.next_token();
            record(self.start);
            let done = token == Token::Eof;
            tokens.push(token);
            if done {
                return tokens;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_function() {
        let input = "function foo() external {}";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();

        assert_eq!(
            tokens,
            Vec::from([
                Token::Function,
                Token::Identifier("foo".to_string()),
                Token::LeftParen,
                Token::RightParen,
                Token::External,
                Token::LeftBrace,
                Token::RightBrace,
                Token::Eof,
            ])
        );
    }

    #[test]
    fn array_parameter() {
        let input = "function bar(uint256[3] memory arr) external {}";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();

        assert_eq!(
            tokens,
            Vec::from([
                Token::Function,
                Token::Identifier("bar".to_string()),
                Token::LeftParen,
                Token::Type("uint256".to_string()),
                Token::LeftBracket,
                Token::Number("3".to_string()),
                Token::RightBracket,
                Token::Memory,
                Token::Identifier("arr".to_string()),
                Token::RightParen,
                Token::External,
                Token::LeftBrace,
                Token::RightBrace,
                Token::Eof,
            ])
        );
    }

    #[test]
    fn function_with_params() {
        let input = r#"
            function transfer(address to, uint256 amount) external returns bool {
                return true;
            }
        "#;
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();

        assert_eq!(
            tokens,
            Vec::from([
                Token::Function,
                Token::Identifier("transfer".to_string()),
                Token::LeftParen,
                Token::Type("address".to_string()),
                Token::Identifier("to".to_string()),
                Token::Comma,
                Token::Type("uint256".to_string()),
                Token::Identifier("amount".to_string()),
                Token::RightParen,
                Token::External,
                Token::Returns,
                Token::Type("bool".to_string()),
                Token::LeftBrace,
                Token::Return,
                Token::Identifier("true".to_string()), // actually not an identifier but we don't care
                Token::Semicolon,
                Token::RightBrace,
                Token::Eof,
            ])
        );
    }

    #[test]
    fn comments() {
        let input = r#"
            // This is a comment
            function foo() external {}
            /* This is a
               multi-line comment */
        "#;
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        assert_eq!(
            tokens,
            Vec::from([
                Token::Function,
                Token::Identifier("foo".to_string()),
                Token::LeftParen,
                Token::RightParen,
                Token::External,
                Token::LeftBrace,
                Token::RightBrace,
                Token::Eof,
            ])
        );
    }
}
