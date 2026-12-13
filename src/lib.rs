pub mod ast;
pub mod database;
pub mod lexer;
pub mod output;
pub mod parser;
pub mod selector;

use ast::Visibility;
use output::FunctionOutput;

/// Extract public and external functions followed by public state variable getters.
pub fn extract_functions(source: &str) -> Vec<FunctionOutput> {
    extract_with_diagnostics(source).0
}

#[derive(Debug)]
pub struct Diagnostic {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// Return partial results and declaration errors with one-based source positions.
pub fn extract_with_diagnostics(source: &str) -> (Vec<FunctionOutput>, Vec<Diagnostic>) {
    let mut lexer = lexer::Lexer::new(source);
    let mut locations = Vec::new();
    let tokens = lexer.tokenize_with_positions(|position| locations.push(position));
    let mut parser = parser::Parser::new(tokens);
    let (functions, variables) = parser.parse_all_symbols();
    let diagnostics = parser
        .errors
        .into_iter()
        .map(|(index, message)| {
            let (line, column) = locations[index];
            Diagnostic {
                line,
                column,
                message,
            }
        })
        .collect();
    let outputs = functions
        .iter()
        .filter(|f| matches!(f.visibility, Visibility::External | Visibility::Public))
        .map(FunctionOutput::from_function)
        .chain(variables.iter().filter_map(FunctionOutput::from_variable))
        .collect();
    (outputs, diagnostics)
}
