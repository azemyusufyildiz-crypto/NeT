//! NeT derleyicisi: lexer -> parser -> AST -> tip denetimi (HIR) -> MIR -> ödünç denetimi -> LLVM IR.
#![allow(clippy::large_enum_variant, clippy::result_unit_err, clippy::only_used_in_recursion, clippy::unnecessary_fold)]
pub mod ast;
pub mod borrowck;
pub mod check;
pub mod codegen;
pub mod derive;
pub mod own;
pub mod diag;
pub mod dil;
pub mod doc;
pub mod driver;
pub mod dwarf;
pub mod exhaust;
pub mod fmt;
pub mod hir;
pub mod infer;
pub mod json;
pub mod lexer;
pub mod lower;
pub mod lsp;
pub mod mir;
pub mod parser;
pub mod pkg;
pub mod resolve;
pub mod types;
pub mod walk;
pub mod wasm;
