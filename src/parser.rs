use crate::{
    ast::{DataLocation, Function, Mutability, Parameter, Type, Variable, Visibility},
    lexer::Token,
};

pub struct Parser {
    tokens: Vec<Token>,
    position: usize,
    contract: Option<String>,
    pub(crate) errors: Vec<(usize, String)>,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Parser {
            tokens,
            position: 0,
            contract: None,
            errors: Vec::new(),
        }
    }

    fn current(&self) -> &Token {
        self.tokens.get(self.position).unwrap_or(&Token::Eof)
    }

    fn advance(&mut self) {
        if self.position < self.tokens.len() {
            self.position += 1;
        }
    }

    fn expect(&mut self, expected: Token) -> Result<(), String> {
        if self.current() == &expected {
            self.advance();
            Ok(())
        } else {
            Err(format!(
                "unexpected token: {:?}, expected: {:?}",
                self.current(),
                expected
            ))
        }
    }

    fn advance_braced_block(&mut self) {
        if self.current() != &Token::LeftBrace {
            return;
        }

        let mut depth = 0;
        while self.current() != &Token::Eof {
            match self.current() {
                Token::LeftBrace => {
                    depth += 1;
                    self.advance();
                }
                Token::RightBrace => {
                    depth -= 1;
                    self.advance();
                    if depth == 0 {
                        break;
                    }
                }
                _ => self.advance(),
            }
        }
    }

    fn skip_arguments(&mut self) -> Result<(), String> {
        self.expect(Token::LeftParen)?;
        let mut depth = 1;
        while depth > 0 {
            match self.current() {
                Token::LeftParen => depth += 1,
                Token::RightParen => depth -= 1,
                Token::Eof
                | Token::Function
                | Token::Semicolon
                | Token::LeftBrace
                | Token::RightBrace => return Err("expected closing parenthesis".into()),
                _ => {}
            }
            self.advance();
        }
        Ok(())
    }

    fn modifiers(
        &mut self,
        default: Visibility,
        function: bool,
    ) -> Result<(Visibility, Option<Mutability>), String> {
        let mut visibility = default;
        let mut mutability = None;
        loop {
            match self.current() {
                Token::External | Token::Public | Token::Private | Token::Internal => {
                    visibility = self.parse_visibility(visibility)
                }
                Token::View | Token::Pure | Token::Payable if function => {
                    mutability = self.parse_state_mutability()
                }
                Token::Identifier(name)
                    if function
                        || matches!(name.as_str(), "constant" | "immutable" | "override") =>
                {
                    self.advance();
                    if self.current() == &Token::LeftParen {
                        self.skip_arguments()?;
                    }
                }
                _ => break,
            }
        }
        Ok((visibility, mutability))
    }

    pub fn parse_variable(&mut self) -> Result<Variable, String> {
        let type_name = self.parse_type()?;
        let (visibility, _) = self.modifiers(Visibility::Internal, false)?;

        let name = match self.current() {
            Token::Identifier(n) => {
                let name = n.clone();
                self.advance();
                name
            }
            _ => return Err(format!("expected identifier, found: {:?}", self.current())),
        };

        if self.current() == &Token::Unknown('=') {
            while !matches!(
                self.current(),
                Token::Semicolon | Token::Function | Token::Eof | Token::RightBrace
            ) {
                if self.current() == &Token::LeftBrace {
                    self.advance_braced_block();
                } else {
                    self.advance();
                }
            }
        }
        self.expect(Token::Semicolon)?;

        let returns = Parameter {
            type_name: type_name.clone(),
            name: None,
            data_location: None,
        };

        Ok(Variable {
            contract: self.contract.clone(),
            type_name,
            name,
            visibility,
            returns,
        })
    }

    pub fn parse_function(&mut self) -> Result<Function, String> {
        self.expect(Token::Function)?;

        let name = match self.current() {
            Token::Identifier(n) => {
                let name = n.clone();
                self.advance();
                name
            }
            _ => return Err(format!("expected identifier, found: {:?}", self.current())),
        };

        self.expect(Token::LeftParen)?;
        let parameters = self.parse_parameter_list()?;
        self.expect(Token::RightParen)?;

        let (visibility, mutability) = self.modifiers(Visibility::Public, true)?;
        let returns = if self.current() == &Token::Returns {
            self.advance();
            self.expect(Token::LeftParen)?;
            let ret = self.parse_parameter_list()?;
            self.expect(Token::RightParen)?;
            Some(ret)
        } else {
            None
        };

        match self.current() {
            Token::Semicolon => self.advance(),
            Token::LeftBrace => self.advance_braced_block(),
            Token::Eof => {}
            _ => return Err("expected function body or semicolon".into()),
        }

        Ok(Function {
            contract: self.contract.clone(),
            name,
            parameters,
            visibility,
            mutability,
            returns,
        })
    }

    fn parse_parameter_list(&mut self) -> Result<Vec<Parameter>, String> {
        let mut params = Vec::new();

        if self.current() == &Token::RightParen {
            return Ok(params);
        }

        loop {
            let param = self.parse_parameter()?;
            params.push(param);

            if self.current() == &Token::Comma {
                self.advance();
            } else {
                break;
            }
        }

        Ok(params)
    }

    fn parse_parameter(&mut self) -> Result<Parameter, String> {
        let type_name = self.parse_type()?;

        if matches!(&type_name, Type::Elementary(name) if name == "address")
            && self.current() == &Token::Payable
        {
            self.advance();
        }
        let data_location = match self.current() {
            Token::Memory => {
                self.advance();
                Some(DataLocation::Memory)
            }
            Token::Calldata => {
                self.advance();
                Some(DataLocation::Calldata)
            }
            Token::Storage => {
                self.advance();
                Some(DataLocation::Storage)
            }
            _ => None,
        };

        let name = match self.current() {
            Token::Identifier(n) => {
                let name = n.clone();
                self.advance();
                Some(name)
            }
            _ => None,
        };

        Ok(Parameter {
            type_name,
            name,
            data_location,
        })
    }

    fn parse_type(&mut self) -> Result<Type, String> {
        if self.current() == &Token::Mapping {
            self.advance();
            self.expect(Token::LeftParen)?;

            let key_type = self.parse_type()?;

            self.expect(Token::Arrow)?;

            let value_type = self.parse_type()?; // recursive, value could be another mapping

            self.expect(Token::RightParen)?;

            return Ok(Type::Mapping(Box::new(key_type), Box::new(value_type)));
        }

        let mut base_type = match self.current() {
            Token::Type(t) => {
                let type_name = t.clone();
                self.advance();
                Type::Elementary(type_name)
            }
            Token::Identifier(t) => {
                let type_name = t.clone();
                self.advance();
                Type::Elementary(type_name)
            }
            _ => return Err("expected type".to_string()),
        };

        while self.current() == &Token::LeftBracket {
            self.advance();
            base_type = if let Token::Number(size) = self.current() {
                let size = size.parse().map_err(|_| "invalid array size")?;
                self.advance();
                Type::FixedArray(Box::new(base_type), size)
            } else {
                Type::Array(Box::new(base_type))
            };
            self.expect(Token::RightBracket)?;
        }
        Ok(base_type)
    }

    fn parse_visibility(&mut self, default: Visibility) -> Visibility {
        let visibility = match self.current() {
            Token::External => Visibility::External,
            Token::Public => Visibility::Public,
            Token::Internal => Visibility::Internal,
            Token::Private => Visibility::Private,
            _ => return default,
        };
        self.advance();
        visibility
    }

    fn parse_state_mutability(&mut self) -> Option<Mutability> {
        match self.current() {
            Token::Pure => {
                self.advance();
                Some(Mutability::Pure)
            }
            Token::View => {
                self.advance();
                Some(Mutability::View)
            }
            Token::Payable => {
                self.advance();
                Some(Mutability::Payable)
            }
            _ => None,
        }
    }

    fn container(token: &Token) -> bool {
        matches!(token, Token::Contract)
            || matches!(token, Token::Identifier(s) if matches!(s.as_str(), "interface" | "library"))
    }

    // Consume an unsupported declaration or recover at the next member.
    fn skip_member(&mut self) {
        loop {
            match self.current() {
                Token::LeftBrace => {
                    self.advance_braced_block();
                    return;
                }
                Token::Semicolon => {
                    self.advance();
                    return;
                }
                Token::Function | Token::RightBrace | Token::Eof => return,
                t if Self::container(t) => return,
                _ => self.advance(),
            }
        }
    }

    pub fn parse_all_symbols(&mut self) -> (Vec<Function>, Vec<Variable>) {
        let mut functions = Vec::new();
        let mut variables = Vec::new();
        // Keep accepting standalone member snippets without a contract wrapper.
        let snippet = !self.tokens.iter().any(|t| {
            Self::container(t) || matches!(t, Token::Identifier(name) if name == "pragma")
        });
        let mut inside = snippet;

        while self.current() != &Token::Eof {
            match self.current() {
                t if Self::container(t) => {
                    self.advance();
                    self.contract = match self.current() {
                        Token::Identifier(name) => Some(name.clone()),
                        _ => None,
                    };
                    while !matches!(
                        self.current(),
                        Token::LeftBrace | Token::Semicolon | Token::Eof
                    ) {
                        self.advance();
                    }
                    inside = self.current() == &Token::LeftBrace;
                    self.advance();
                }
                Token::RightBrace => {
                    self.contract = None;
                    inside = snippet;
                    self.advance();
                }
                Token::Function if inside => match self.parse_function() {
                    Ok(func) => functions.push(func),
                    Err(message) => {
                        self.errors.push((self.position, message));
                        self.skip_member();
                    }
                },
                Token::Type(_) | Token::Mapping if inside => match self.parse_variable() {
                    Ok(var) => variables.push(var),
                    Err(message) => {
                        self.errors.push((self.position, message));
                        self.skip_member();
                    }
                },
                Token::Function => {
                    self.advance();
                    self.skip_member();
                }
                Token::LeftBrace => self.advance_braced_block(),
                _ => self.skip_member(),
            }
        }
        (functions, variables)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;

    #[test]
    fn variable() {
        let input = "uint256 public number;";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let var = parser.parse_variable().unwrap();

        assert_eq!(var.name, "number");
        assert_eq!(var.visibility, Visibility::Public);
        assert_eq!(var.type_name.canonical(), "uint256");
        assert_eq!(var.returns.type_name.canonical(), "uint256");
    }

    #[test]
    fn simple() {
        let input = "function foo() external {}";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let func = parser.parse_function().unwrap();

        assert_eq!(func.name, "foo");
        assert_eq!(func.parameters.len(), 0);
        assert_eq!(func.visibility, Visibility::External);
        assert_eq!(func.signature(), "foo()");
    }

    #[test]
    fn parameters() {
        let input = "function transfer(address to, uint256 amount) external";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let func = parser.parse_function().unwrap();

        assert_eq!(func.name, "transfer");
        assert_eq!(func.parameters.len(), 2);
        assert_eq!(func.parameters[0].type_name.canonical(), "address");
        assert_eq!(func.parameters[1].type_name.canonical(), "uint256");
        assert_eq!(func.signature(), "transfer(address,uint256)");
    }

    #[test]
    fn canonical() {
        let input = "function foo(uint x) external";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let func = parser.parse_function().unwrap();

        // uint -> uint256
        assert_eq!(func.signature(), "foo(uint256)");
    }

    #[test]
    fn arrays() {
        let input = "function bar(uint256[] memory arr, uint256[3] memory fixed) external";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let func = parser.parse_function().unwrap();

        assert_eq!(func.signature(), "bar(uint256[],uint256[3])");
    }

    #[test]
    fn function_with_body_and_public_visibility() {
        let input = "function setValue(uint256 _value) public { value = _value; }";
        let mut lexer = Lexer::new(input);
        let tokens = lexer.tokenize();
        let mut parser = Parser::new(tokens);
        let func = parser.parse_function().unwrap();

        assert_eq!(func.name, "setValue");
        assert_eq!(func.parameters.len(), 1);
        assert_eq!(func.parameters[0].type_name.canonical(), "uint256");
        assert_eq!(func.visibility, Visibility::Public);
        assert_eq!(func.signature(), "setValue(uint256)");
    }
}
