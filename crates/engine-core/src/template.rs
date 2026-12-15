//! 输出模板：`{{expr}}`、`{{#if expr}}…{{else}}…{{/if}}`、`{{#each x in expr}}…{{/each}}`、`{{! 注释}}`。
//!
//! 独占一行的块标签（只有空白 + 标签）会连同换行一起去掉，方便写表格。

use crate::expr::{self, Env, Expr, Locals};
use crate::value::Value;

#[derive(Debug, Clone)]
pub enum Node {
    Text(String),
    Expr(Expr),
    If(Expr, Vec<Node>, Vec<Node>),
    Each(String, Expr, Vec<Node>),
}

#[derive(Debug, Clone, Default)]
pub struct Template {
    pub nodes: Vec<Node>,
}

#[derive(Debug)]
enum Piece {
    Text(String),
    Expr(String),
    If(String),
    Else,
    EndIf,
    Each(String, String),
    EndEach,
}

/// `{{! 注释 }}`：叹号后面跟空白（或什么都没有）才是注释，`{{!flag ? …}}` 是取反表达式。
fn is_comment(tag: &str) -> bool {
    tag.strip_prefix('!')
        .is_some_and(|r| r.is_empty() || r.starts_with(char::is_whitespace))
}

fn is_block(tag: &str) -> bool {
    tag.starts_with('#') || tag.starts_with('/') || tag == "else" || is_comment(tag)
}

fn split(src: &str) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::new();
    let mut rest = src;
    let mut text = String::new();
    while let Some(start) = rest.find("{{") {
        let (before, after) = rest.split_at(start);
        let end = after.find("}}").ok_or("模板缺少 '}}'")?;
        let tag = after[2..end].trim();
        let mut tail = &after[end + 2..];
        text.push_str(before);
        if is_block(tag) {
            // 独占一行：去掉本行前面的空白和后面的换行
            let line_start = text.rfind('\n').map(|i| i + 1).unwrap_or(0);
            let standalone_before = text[line_start..].chars().all(|c| c == ' ' || c == '\t');
            let trimmed_tail = tail.trim_start_matches([' ', '\t']);
            let standalone_after = trimmed_tail.is_empty() || trimmed_tail.starts_with('\n');
            if standalone_before && standalone_after {
                text.truncate(line_start);
                tail = trimmed_tail.strip_prefix('\n').unwrap_or(trimmed_tail);
            }
        }
        if !text.is_empty() {
            pieces.push(Piece::Text(std::mem::take(&mut text)));
        }
        if let Some(c) = tag.strip_prefix("#if ") {
            pieces.push(Piece::If(c.trim().into()));
        } else if tag == "else" {
            pieces.push(Piece::Else);
        } else if tag == "/if" {
            pieces.push(Piece::EndIf);
        } else if let Some(h) = tag.strip_prefix("#each ") {
            let (var, list) = h
                .split_once(" in ")
                .ok_or_else(|| format!("each 语法应为 {{{{#each x in 列表}}}}：'{tag}'"))?;
            pieces.push(Piece::Each(var.trim().into(), list.trim().into()));
        } else if tag == "/each" {
            pieces.push(Piece::EndEach);
        } else if is_comment(tag) {
            // 注释
        } else if tag.starts_with('#') || tag.starts_with('/') {
            return Err(format!("未知模板标签 '{{{{{tag}}}}}'"));
        } else {
            pieces.push(Piece::Expr(tag.into()));
        }
        rest = tail;
    }
    text.push_str(rest);
    if !text.is_empty() {
        pieces.push(Piece::Text(text));
    }
    Ok(pieces)
}

fn build(
    it: &mut std::iter::Peekable<std::vec::IntoIter<Piece>>,
    stop: &[&str],
) -> Result<(Vec<Node>, Option<&'static str>), String> {
    let mut nodes = Vec::new();
    while let Some(p) = it.next() {
        match p {
            Piece::Text(t) => nodes.push(Node::Text(t)),
            Piece::Expr(e) => nodes.push(Node::Expr(
                expr::parse(&e).map_err(|m| format!("{{{{{e}}}}}: {m}"))?,
            )),
            Piece::If(c) => {
                let cond = expr::parse(&c).map_err(|m| format!("{{{{#if {c}}}}}: {m}"))?;
                let (then, end) = build(it, &["else", "/if"])?;
                let els = match end {
                    Some("else") => build(it, &["/if"])?.0,
                    Some(_) => Vec::new(),
                    None => return Err("缺少 {{/if}}".into()),
                };
                nodes.push(Node::If(cond, then, els));
            }
            Piece::Each(var, list) => {
                let l = expr::parse(&list).map_err(|m| format!("{{{{#each}}}} {list}: {m}"))?;
                let (body, end) = build(it, &["/each"])?;
                if end.is_none() {
                    return Err("缺少 {{/each}}".into());
                }
                nodes.push(Node::Each(var, l, body));
            }
            Piece::Else if stop.contains(&"else") => return Ok((nodes, Some("else"))),
            Piece::EndIf if stop.contains(&"/if") => return Ok((nodes, Some("/if"))),
            Piece::EndEach if stop.contains(&"/each") => return Ok((nodes, Some("/each"))),
            other => return Err(format!("模板标签不配对：{other:?}")),
        }
    }
    Ok((nodes, None))
}

impl Template {
    pub fn parse(src: &str) -> Result<Template, String> {
        let pieces = split(src)?;
        let mut it = pieces.into_iter().peekable();
        let (nodes, _) = build(&mut it, &[])?;
        Ok(Template { nodes })
    }

    pub fn render(&self, env: &mut dyn Env, locals: &Locals) -> Result<String, String> {
        let mut out = String::new();
        let mut locals = locals.clone();
        render_nodes(&self.nodes, env, &mut locals, &mut out)?;
        Ok(out)
    }

    /// 遍历所有表达式，同时给出每个表达式处可见的循环变量。
    pub fn visit<'a>(&'a self, f: &mut dyn FnMut(&'a Expr, &[&'a str])) {
        fn walk<'a>(
            nodes: &'a [Node],
            scope: &mut Vec<&'a str>,
            f: &mut dyn FnMut(&'a Expr, &[&'a str]),
        ) {
            for n in nodes {
                match n {
                    Node::Text(_) => {}
                    Node::Expr(e) => f(e, scope),
                    Node::If(c, a, b) => {
                        f(c, scope);
                        walk(a, scope, f);
                        walk(b, scope, f);
                    }
                    Node::Each(v, l, body) => {
                        f(l, scope);
                        scope.push(v);
                        walk(body, scope, f);
                        scope.pop();
                    }
                }
            }
        }
        walk(&self.nodes, &mut Vec::new(), f);
    }
}

fn render_nodes(
    nodes: &[Node],
    env: &mut dyn Env,
    locals: &mut Locals,
    out: &mut String,
) -> Result<(), String> {
    for n in nodes {
        match n {
            Node::Text(t) => out.push_str(t),
            Node::Expr(e) => out.push_str(&expr::eval(e, env, locals)?.to_string()),
            Node::If(c, a, b) => {
                let branch = if expr::eval(c, env, locals)?.truthy() {
                    a
                } else {
                    b
                };
                render_nodes(branch, env, locals, out)?;
            }
            Node::Each(var, list, body) => {
                let items = match expr::eval(list, env, locals)? {
                    Value::List(l) => l,
                    v => return Err(format!("#each 需要列表，得到 {}", v.type_name())),
                };
                for item in items {
                    locals.push((var.clone(), item));
                    let r = render_nodes(body, env, locals, out);
                    locals.pop();
                    r?;
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct E;
    impl Env for E {
        fn lookup(&self, n: &str) -> Option<Value> {
            match n {
                "n" => Some(Value::Num(3.0)),
                "down" => Some(Value::Bool(false)),
                _ => None,
            }
        }
        fn call_host(&mut self, _: &str, _: &[Value]) -> Result<Value, String> {
            Ok(Value::Num(0.0))
        }
    }

    fn r(src: &str) -> String {
        Template::parse(src)
            .unwrap()
            .render(&mut E, &vec![])
            .unwrap()
    }

    #[test]
    fn bang_is_comment_only_with_space() {
        assert_eq!(r("a{{! 这是注释 }}b"), "ab");
        assert_eq!(r("{{!down ? 'up' : 'dead'}}"), "up");
    }

    #[test]
    fn interpolation() {
        assert_eq!(r("cpu {{ n * 10 }}%"), "cpu 30%");
    }

    #[test]
    fn standalone_block_lines_vanish() {
        let src = "head\n  {{#each i in range(n)}}\nrow {{i}}\n  {{/each}}\ntail";
        assert_eq!(r(src), "head\nrow 0\nrow 1\nrow 2\ntail");
    }

    #[test]
    fn inline_if_else() {
        assert_eq!(r("db is {{#if down}}down{{else}}up{{/if}}!"), "db is up!");
    }

    #[test]
    fn nested() {
        let src = "{{#each i in range(n)}}{{#if i % 2 == 0}}{{i}}{{/if}}{{/each}}";
        assert_eq!(r(src), "02");
    }

    #[test]
    fn errors() {
        assert!(Template::parse("{{#if n}}x").is_err());
        assert!(Template::parse("{{/each}}").is_err());
        assert!(Template::parse("{{ 1 + }}").is_err());
        assert!(Template::parse("{{#wat}}").is_err());
    }
}
