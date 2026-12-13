pub mod ast;
pub mod lexer;
pub mod output;
pub mod parser;
pub mod selector;

use ast::Visibility;
use output::FunctionOutput;

/// Extract public and external functions followed by public state variable getters.
pub fn extract_functions(source: &str) -> Vec<FunctionOutput> {
    let tokens = lexer::Lexer::new(source).tokenize();
    let (functions, variables) = parser::Parser::new(tokens).parse_all_symbols();
    functions
        .iter()
        .filter(|f| matches!(f.visibility, Visibility::External | Visibility::Public))
        .map(FunctionOutput::from_function)
        .chain(variables.iter().filter_map(FunctionOutput::from_variable))
        .collect()
}
