//! `cargo xtask borrows`: a `RefCell` borrow that lasts through a block.
//!
//! A temporary in the expression an `if let`, `while let`, `match` or `for` looks at lives to the
//! end of the whole statement. With `.borrow()` or `.borrow_mut()` there, the cell stays borrowed
//! while the body runs, and a body that comes back to the same cell aborts the process (#1452,
//! #1480). Whether it can come back is not something a reader can be sure of through GTK's signals,
//! so every such borrow is refused: take the value out with a `let` first.
//!
//! Clippy does not cover this: `significant_drop_in_scrutinee` does not count `std`'s `Ref`.
//! Code inside a macro's arguments is not read.

use proc_macro2::Span;
use std::{error::Error, fs, path::Path};
use syn::visit::{self, Visit};

/// One borrow that outlives the expression it is written in.
#[derive(Debug, PartialEq, Eq)]
pub struct Site {
    pub file: String,
    pub line: usize,
    pub statement: &'static str,
}

/// The borrows in one looked-at expression that are still held when the body runs. A block or a
/// closure drops its own temporaries, so nothing inside one counts.
#[derive(Default)]
struct Held(Vec<Span>);

impl<'ast> Visit<'ast> for Held {
    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        if (call.method == "borrow" || call.method == "borrow_mut") && call.args.is_empty() {
            self.0.push(call.method.span());
        }
        visit::visit_expr_method_call(self, call);
    }
    fn visit_block(&mut self, _: &'ast syn::Block) {}
    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
}

#[derive(Default)]
struct Finder(Vec<(usize, &'static str)>);

impl Finder {
    fn looked_at(&mut self, expr: &syn::Expr, statement: &'static str) {
        let mut held = Held::default();
        held.visit_expr(expr);
        self.0
            .extend(held.0.iter().map(|span| (span.start().line, statement)));
    }

    /// The `let`s of a condition, through a chain of `&&`. A plain `bool` condition drops its
    /// temporaries before the block.
    fn condition(&mut self, cond: &syn::Expr, statement: &'static str) {
        match cond {
            syn::Expr::Let(binding) => self.looked_at(&binding.expr, statement),
            syn::Expr::Binary(chain) if matches!(chain.op, syn::BinOp::And(_)) => {
                self.condition(&chain.left, statement);
                self.condition(&chain.right, statement);
            }
            _ => (),
        }
    }
}

impl<'ast> Visit<'ast> for Finder {
    fn visit_expr_if(&mut self, expr: &'ast syn::ExprIf) {
        self.condition(&expr.cond, "if let");
        visit::visit_expr_if(self, expr);
    }
    fn visit_expr_while(&mut self, expr: &'ast syn::ExprWhile) {
        self.condition(&expr.cond, "while let");
        visit::visit_expr_while(self, expr);
    }
    fn visit_expr_match(&mut self, expr: &'ast syn::ExprMatch) {
        self.looked_at(&expr.expr, "match");
        visit::visit_expr_match(self, expr);
    }
    fn visit_expr_for_loop(&mut self, expr: &'ast syn::ExprForLoop) {
        self.looked_at(&expr.expr, "for");
        visit::visit_expr_for_loop(self, expr);
    }
}

/// The held borrows in one source file, as line and statement.
fn scan(source: &str) -> Result<Vec<(usize, &'static str)>, syn::Error> {
    let mut finder = Finder::default();
    finder.visit_file(&syn::parse_file(source)?);
    Ok(finder.0)
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<Site>) -> Result<(), Box<dyn Error>> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            if !matches!(entry.file_name().to_str(), Some("target" | ".git")) {
                walk(&path, root, out)?;
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            let file = path
                .strip_prefix(root)?
                .to_string_lossy()
                .replace('\\', "/");
            let found = scan(&fs::read_to_string(&path)?)
                .map_err(|e| format!("{file}: cannot be parsed: {e}"))?;
            out.extend(found.into_iter().map(|(line, statement)| Site {
                file: file.clone(),
                line,
                statement,
            }));
        }
    }
    Ok(())
}

/// Every held borrow under `crates/`, `apps/` and `tools/`.
pub fn find(root: &Path) -> Result<Vec<Site>, Box<dyn Error>> {
    let mut sites = Vec::new();
    for top in ["crates", "apps", "tools"] {
        walk(&root.join(top), root, &mut sites)?;
    }
    Ok(sites)
}

#[cfg(test)]
mod tests {
    use super::scan;

    fn found(body: &str) -> Vec<&'static str> {
        match scan(&format!("fn f() {{ {body} }}")) {
            Ok(sites) => sites.into_iter().map(|(_, s)| s).collect(),
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn a_borrow_that_lasts_through_a_body_is_found() {
        assert_eq!(
            found("if let Some(x) = s.borrow().id() { go(x) }"),
            ["if let"]
        );
        assert_eq!(
            found("if ready && let Some(x) = s.borrow_mut().take() {}"),
            ["if let"]
        );
        assert_eq!(
            found("while let Some(x) = q.borrow_mut().pop() {}"),
            ["while let"]
        );
        assert_eq!(found("match s.borrow().mode() { _ => () }"), ["match"]);
        assert_eq!(found("for x in s.borrow().list().iter() {}"), ["for"]);
        assert_eq!(found("match wrap(s.borrow().len()) { _ => () }"), ["match"]);
    }

    #[test]
    fn a_borrow_that_is_over_before_the_body_is_not() {
        for body in [
            "let x = s.borrow().id(); if let Some(x) = x {}",
            "if s.borrow().ready() { go() }",
            "if let Some(x) = { let y = s.borrow().id(); y } { go(x) }",
            "match list.map(|s| s.borrow().id()) { _ => () }",
            "let Some(x) = s.borrow().id() else { return };",
            "match key.borrow(other) { _ => () }",
        ] {
            assert!(found(body).is_empty(), "{body}");
        }
    }
}
