//! A parser for the declarative subset of QML used by the runtime.
//!
//! Bindings, signal handlers and function bodies are deliberately kept as raw
//! JavaScript source.  They are compiled by Boa only when a binding is first
//! evaluated, which keeps parsing cheap and lets the parser accept the complete
//! JavaScript expression grammar without duplicating it.

use std::fmt;

#[cfg(feature = "qml-parser")]
use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub imports: Vec<Import>,
    pub root: ObjectDecl,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub uri: String,
    pub version: Option<String>,
    pub qualifier: Option<String>,
    pub is_file: bool,
}

impl Import {
    pub fn module_name(&self) -> &str {
        if self.is_file {
            "file"
        } else {
            self.uri.as_str()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectDecl {
    pub type_name: String,
    pub assignments: Vec<Assignment>,
    pub properties: Vec<PropertyDeclaration>,
    pub signals: Vec<SignalDeclaration>,
    pub functions: Vec<FunctionDeclaration>,
    pub children: Vec<ObjectDecl>,
    pub line: usize,
}

impl ObjectDecl {
    pub fn assignment(&self, name: &str) -> Option<&Assignment> {
        self.assignments.iter().find(|a| a.name == name)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub name: String,
    pub value: ValueExpr,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ValueExpr {
    /// Raw JavaScript expression.
    Binding(String),
    /// A nested object declaration.
    Object(Box<ObjectDecl>),
    /// A literal QML array.  Each item may itself be an object or expression.
    Array(Vec<ValueExpr>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PropertyKind {
    Var,
    Int,
    Real,
    Bool,
    String,
    Color,
    Url,
    List,
    Alias,
}

impl PropertyKind {
    pub fn parse(name: &str) -> Self {
        match name {
            "int" => Self::Int,
            "real" | "double" => Self::Real,
            "bool" => Self::Bool,
            "string" => Self::String,
            "color" => Self::Color,
            "url" => Self::Url,
            "list" => Self::List,
            "alias" => Self::Alias,
            _ => Self::Var,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PropertyDeclaration {
    pub name: String,
    pub type_name: String,
    pub kind: PropertyKind,
    pub default: Option<ValueExpr>,
    pub readonly: bool,
    pub required: bool,
    pub is_default: bool,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SignalDeclaration {
    pub name: String,
    pub parameters: Vec<String>,
    pub line: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDeclaration {
    pub name: String,
    pub parameters: Vec<String>,
    pub body: String,
    pub line: usize,
}

#[cfg(feature = "qml-parser")]
pub fn parse_document(source: &str) -> Result<Document> {
    Parser::new(source).parse_document()
}

#[cfg(feature = "qml-parser")]
pub fn parse_object(source: &str) -> Result<ObjectDecl> {
    let mut parser = Parser::new(source);
    parser.skip_trivia()?;
    let object = parser.parse_object()?;
    parser.skip_trivia()?;
    if !parser.eof() {
        return Err(parser.error("unexpected trailing input"));
    }
    Ok(object)
}

#[cfg(feature = "qml-parser")]
struct Parser<'a> {
    source: &'a str,
    pos: usize,
    line: usize,
}

#[cfg(feature = "qml-parser")]
impl<'a> Parser<'a> {
    fn new(source: &'a str) -> Self {
        Self {
            source,
            pos: 0,
            line: 1,
        }
    }

    fn eof(&self) -> bool {
        self.pos >= self.source.len()
    }

    fn rest(&self) -> &'a str {
        &self.source[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_n(&self, n: usize) -> Option<char> {
        self.rest().chars().nth(n)
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
        }
        Some(ch)
    }

    fn error(&self, message: impl Into<String>) -> Error {
        Error::parse(message, self.line)
    }

    fn skip_trivia(&mut self) -> Result<()> {
        loop {
            while matches!(self.peek(), Some(c) if c.is_whitespace()) {
                self.bump();
            }
            if self.rest().starts_with("//") {
                while let Some(c) = self.bump() {
                    if c == '\n' {
                        break;
                    }
                }
                continue;
            }
            if self.rest().starts_with("/*") {
                self.bump();
                self.bump();
                loop {
                    if self.eof() {
                        return Err(self.error("unterminated block comment"));
                    }
                    if self.rest().starts_with("*/") {
                        self.bump();
                        self.bump();
                        break;
                    }
                    self.bump();
                }
                continue;
            }
            break;
        }
        Ok(())
    }

    /// Skip whitespace but stop at a newline.  QML uses newlines as statement
    /// terminators.
    fn skip_horizontal(&mut self) -> Result<()> {
        loop {
            match self.peek() {
                Some(' ') | Some('\t') | Some('\r') => {
                    self.bump();
                }
                Some('/') if self.rest().starts_with("/*") => {
                    self.skip_trivia()?;
                }
                Some('/') if self.rest().starts_with("//") => return Ok(()),
                _ => break,
            }
        }
        Ok(())
    }

    fn starts_ident(&self) -> bool {
        matches!(self.peek(), Some(c) if c == '_' || c == '$' || c.is_alphabetic())
    }

    fn parse_ident(&mut self) -> Result<String> {
        if !self.starts_ident() {
            return Err(self.error("expected an identifier"));
        }
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c == '_' || c == '$' || c.is_alphanumeric() {
                self.bump();
            } else {
                break;
            }
        }
        Ok(self.source[start..self.pos].to_string())
    }

    fn eat_keyword(&mut self, keyword: &str) -> bool {
        if !self.rest().starts_with(keyword) {
            return false;
        }
        let end = self.pos + keyword.len();
        if let Some(c) = self.source[end..].chars().next() {
            if c == '_' || c == '$' || c.is_alphanumeric() {
                return false;
            }
        }
        self.pos = end;
        true
    }

    fn expect_char(&mut self, expected: char) -> Result<()> {
        match self.bump() {
            Some(c) if c == expected => Ok(()),
            Some(c) => Err(self.error(format!("expected '{expected}', found '{c}'"))),
            None => Err(self.error(format!("expected '{expected}', found end of file"))),
        }
    }

    fn parse_document(&mut self) -> Result<Document> {
        let mut imports = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.eof() {
                return Err(self.error("document contains no object declaration"));
            }
            if self.eat_keyword("import") {
                imports.push(self.parse_import()?);
                continue;
            }
            if self.eat_keyword("pragma") {
                self.skip_to_line_end();
                continue;
            }
            break;
        }
        let root = self.parse_object()?;
        self.skip_trivia()?;
        if !self.eof() {
            return Err(self.error("unexpected input after the root object"));
        }
        Ok(Document { imports, root })
    }

    fn skip_to_line_end(&mut self) {
        while let Some(c) = self.peek() {
            if c == '\n' {
                break;
            }
            self.bump();
        }
    }

    fn parse_import(&mut self) -> Result<Import> {
        self.skip_horizontal()?;
        let is_file = self.peek() == Some('"') || self.peek() == Some('\'');
        let uri = if is_file {
            self.parse_string_literal()?
        } else {
            self.parse_qualified_ident()?
        };
        self.skip_horizontal()?;
        let version = if matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
            let start = self.pos;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit() || c == '.') {
                self.bump();
            }
            Some(self.source[start..self.pos].to_string())
        } else {
            None
        };
        self.skip_horizontal()?;
        let qualifier = if self.eat_keyword("as") {
            self.skip_horizontal()?;
            Some(self.parse_ident()?)
        } else {
            None
        };
        self.skip_to_line_end();
        Ok(Import {
            uri,
            version,
            qualifier,
            is_file,
        })
    }

    fn parse_string_literal(&mut self) -> Result<String> {
        let quote = self.bump().ok_or_else(|| self.error("expected string"))?;
        let mut result = String::new();
        loop {
            match self.bump() {
                None => return Err(self.error("unterminated string literal")),
                Some(c) if c == quote => break,
                Some('\\') => {
                    let escaped = self
                        .bump()
                        .ok_or_else(|| self.error("unterminated escape sequence"))?;
                    match escaped {
                        'n' => result.push('\n'),
                        'r' => result.push('\r'),
                        't' => result.push('\t'),
                        '"' | '\'' | '\\' | '/' => result.push(escaped),
                        other => {
                            result.push('\\');
                            result.push(other);
                        }
                    }
                }
                Some(c) => result.push(c),
            }
        }
        Ok(result)
    }

    fn parse_qualified_ident(&mut self) -> Result<String> {
        let mut result = self.parse_ident()?;
        loop {
            let save = self.pos;
            self.skip_horizontal()?;
            if self.peek() == Some('.') {
                self.bump();
                self.skip_horizontal()?;
                result.push('.');
                result.push_str(&self.parse_ident()?);
            } else {
                self.pos = save;
                break;
            }
        }
        Ok(result)
    }

    fn parse_object(&mut self) -> Result<ObjectDecl> {
        self.skip_trivia()?;
        let line = self.line;
        let type_name = self.parse_qualified_ident()?;
        self.skip_horizontal()?;
        if self.peek() != Some('{') {
            return Err(self.error(format!("expected '{{' after object type '{type_name}'")));
        }
        self.parse_object_body(type_name, line)
    }

    fn parse_object_body(&mut self, type_name: String, line: usize) -> Result<ObjectDecl> {
        self.expect_char('{')?;
        let mut object = ObjectDecl {
            type_name,
            assignments: Vec::new(),
            properties: Vec::new(),
            signals: Vec::new(),
            functions: Vec::new(),
            children: Vec::new(),
            line,
        };
        loop {
            self.skip_trivia()?;
            if self.eof() {
                return Err(self.error("unterminated object declaration"));
            }
            if self.peek() == Some('}') {
                self.bump();
                break;
            }
            if self.peek() == Some(';') || self.peek() == Some(',') {
                self.bump();
                continue;
            }
            self.parse_member(&mut object)?;
        }
        Ok(object)
    }

    fn parse_member(&mut self, object: &mut ObjectDecl) -> Result<()> {
        let line = self.line;
        let mut readonly = false;
        let mut required = false;
        let mut is_default = false;

        loop {
            let save = self.pos;
            if self.eat_keyword("readonly") {
                readonly = true;
                self.skip_trivia()?;
            } else if self.eat_keyword("required") {
                required = true;
                self.skip_trivia()?;
            } else if self.eat_keyword("default") {
                is_default = true;
                self.skip_trivia()?;
            } else {
                self.pos = save;
                break;
            }
        }

        {
            let save = self.pos;
            if self.eat_keyword("property") {
                self.skip_horizontal()?;
                if self.peek() == Some(':') {
                    // `property` is also a valid property name (notably on
                    // QML animations).  A colon means this is an assignment,
                    // not a property declaration.
                    self.pos = save;
                } else {
                    return self.parse_property_decl(object, readonly, required, is_default, line);
                }
            }
        }
        if self.eat_keyword("signal") {
            self.skip_horizontal()?;
            let name = self.parse_ident()?;
            let parameters = self.parse_parameter_names()?;
            self.consume_line_terminator()?;
            object.signals.push(SignalDeclaration {
                name,
                parameters,
                line,
            });
            return Ok(());
        }
        if self.eat_keyword("function") {
            self.skip_horizontal()?;
            let name = self.parse_ident()?;
            let parameters = self.parse_parameter_names()?;
            self.skip_trivia()?;
            if self.peek() != Some('{') {
                return Err(self.error("expected function body"));
            }
            let body = self.capture_balanced_braces()?;
            object.functions.push(FunctionDeclaration {
                name,
                parameters,
                body,
                line,
            });
            return Ok(());
        }
        if self.eat_keyword("enum") {
            // Enum declarations are accepted but their members are not inserted
            // into the expression scope yet.
            self.skip_to_line_end();
            return Ok(());
        }

        if readonly || required || is_default {
            return Err(self.error("expected a property declaration after modifier"));
        }

        self.skip_trivia()?;
        let name = self.parse_qualified_ident()?;
        self.skip_horizontal()?;
        if name == "Behavior" && self.eat_keyword("on") {
            self.skip_horizontal()?;
            let property = self.parse_qualified_ident()?;
            self.skip_horizontal()?;
            if self.peek() != Some('{') {
                return Err(self.error(format!("expected '{{' after 'Behavior on {property}'")));
            }
            let mut behavior = self.parse_object_body(name, line)?;
            behavior.assignments.push(Assignment {
                name: "property".into(),
                value: ValueExpr::Binding(format!("\"{property}\"")),
                line,
            });
            object.children.push(behavior);
            return Ok(());
        }
        match self.peek() {
            Some(':') => {
                self.bump();
                let value = self.parse_value(&name)?;
                object.assignments.push(Assignment { name, value, line });
            }
            Some('{') => {
                let child = self.parse_object_body(name, line)?;
                object.children.push(child);
            }
            _ => {
                return Err(self.error(format!("expected ':' or '{{' after member '{name}'")));
            }
        }
        Ok(())
    }

    fn parse_property_decl(
        &mut self,
        object: &mut ObjectDecl,
        readonly: bool,
        required: bool,
        is_default: bool,
        line: usize,
    ) -> Result<()> {
        self.skip_horizontal()?;
        let type_name = self.parse_qualified_ident()?;
        self.skip_horizontal()?;
        let name = self.parse_ident()?;
        self.skip_horizontal()?;
        let default = if self.peek() == Some(':') {
            self.bump();
            Some(self.parse_value(&name)?)
        } else {
            self.consume_line_terminator()?;
            None
        };
        let kind = if type_name.starts_with("list<") {
            PropertyKind::List
        } else {
            PropertyKind::parse(&type_name)
        };
        object.properties.push(PropertyDeclaration {
            name,
            type_name,
            kind,
            default,
            readonly,
            required,
            is_default,
            line,
        });
        Ok(())
    }

    fn parse_parameter_names(&mut self) -> Result<Vec<String>> {
        self.skip_horizontal()?;
        if self.peek() != Some('(') {
            return Ok(Vec::new());
        }
        self.bump();
        let start = self.pos;
        let mut depth = 1usize;
        let mut quote = None;
        while let Some(c) = self.peek() {
            if let Some(q) = quote {
                if c == '\\' {
                    self.bump();
                    self.bump();
                    continue;
                }
                if c == q {
                    quote = None;
                }
                self.bump();
                continue;
            }
            match c {
                '\'' | '"' => {
                    quote = Some(c);
                    self.bump();
                }
                '(' | '[' | '{' => {
                    depth += 1;
                    self.bump();
                }
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                    self.bump();
                }
                ']' | '}' => {
                    depth = depth.saturating_sub(1);
                    self.bump();
                }
                _ => {
                    self.bump();
                }
            }
        }
        if depth != 0 {
            return Err(self.error("unterminated parameter list"));
        }
        let end = self.pos;
        self.expect_char(')')?;
        let raw = &self.source[start..end];
        let mut parameters = Vec::new();
        for segment in split_parameters(raw) {
            let name = last_identifier(segment);
            if let Some(name) = name {
                parameters.push(name);
            }
        }
        Ok(parameters)
    }

    fn consume_line_terminator(&mut self) -> Result<()> {
        self.skip_horizontal()?;
        if self.peek() == Some(';') {
            self.bump();
            return Ok(());
        }
        match self.peek() {
            Some('\n') | Some('}') | None => Ok(()),
            Some('/') if self.rest().starts_with("//") => Ok(()),
            Some(_) => Err(self.error("expected end of line")),
        }
    }

    fn parse_value(&mut self, name: &str) -> Result<ValueExpr> {
        self.skip_horizontal()?;
        match self.peek() {
            Some('[') => self.parse_array(),
            Some('{') => {
                // Handlers always take a block.  Other properties may also use a
                // block expression, but those are wrapped as raw JS.
                if is_handler_name(name) {
                    let body = self.capture_balanced_braces()?;
                    Ok(ValueExpr::Binding(body))
                } else {
                    let body = self.parse_js_until_boundary(false)?;
                    Ok(ValueExpr::Binding(body))
                }
            }
            _ => {
                let save = self.pos;
                if self.starts_ident() {
                    if let Ok(type_name) = self.parse_qualified_ident() {
                        self.skip_horizontal()?;
                        if self.peek() == Some('{') {
                            let line = self.line;
                            let child = self.parse_object_body(type_name, line)?;
                            return Ok(ValueExpr::Object(Box::new(child)));
                        }
                    }
                }
                self.pos = save;
                let expression = self.parse_js_until_boundary(false)?;
                Ok(ValueExpr::Binding(expression))
            }
        }
    }

    fn parse_array(&mut self) -> Result<ValueExpr> {
        self.expect_char('[')?;
        let mut values = Vec::new();
        loop {
            self.skip_trivia()?;
            if self.eof() {
                return Err(self.error("unterminated array"));
            }
            if self.peek() == Some(']') {
                self.bump();
                break;
            }
            if self.peek() == Some(',') {
                self.bump();
                continue;
            }

            let save = self.pos;
            let mut object_head = None;
            if self.starts_ident() {
                if let Ok(type_name) = self.parse_qualified_ident() {
                    self.skip_horizontal()?;
                    if self.peek() == Some('{') {
                        object_head = Some(type_name);
                    }
                }
            }
            if let Some(type_name) = object_head {
                let line = self.line;
                let child = self.parse_object_body(type_name, line)?;
                values.push(ValueExpr::Object(Box::new(child)));
            } else {
                self.pos = save;
                let expression = self.parse_js_until_boundary(true)?;
                if expression.trim().is_empty() {
                    return Err(self.error("expected an array element"));
                }
                values.push(ValueExpr::Binding(expression));
            }

            self.skip_trivia()?;
            match self.peek() {
                Some(',') => {
                    self.bump();
                }
                Some(']') => {
                    self.bump();
                    break;
                }
                _ => return Err(self.error("expected ',' or ']' in array")),
            }
        }
        Ok(ValueExpr::Array(values))
    }

    fn capture_balanced_braces(&mut self) -> Result<String> {
        self.skip_horizontal()?;
        if self.peek() != Some('{') {
            return Err(self.error("expected a block"));
        }
        let start = self.pos;
        let mut depth = 0usize;
        let mut state = ScanState::Normal;
        let mut prev_significant = None;
        while let Some(c) = self.peek() {
            match state {
                ScanState::Normal => {
                    if c == '/' && self.peek_n(1) == Some('/') {
                        state = ScanState::LineComment;
                        self.bump();
                        self.bump();
                        continue;
                    }
                    if c == '/' && self.peek_n(1) == Some('*') {
                        state = ScanState::BlockComment;
                        self.bump();
                        self.bump();
                        continue;
                    }
                    if c == '"' || c == '\'' {
                        state = ScanState::String(c);
                        self.bump();
                        continue;
                    }
                    if c == '`' {
                        state = ScanState::Template;
                        self.bump();
                        continue;
                    }
                    if c == '/' && slash_starts_regex(prev_significant) {
                        state = ScanState::Regex;
                        self.bump();
                        continue;
                    }
                    if c == '{' {
                        depth += 1;
                    } else if c == '}' {
                        depth -= 1;
                        if depth == 0 {
                            self.bump();
                            return Ok(self.source[start..self.pos].to_string());
                        }
                    }
                    if !c.is_whitespace() {
                        prev_significant = Some(c);
                    }
                    self.bump();
                }
                ScanState::String(quote) => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == quote {
                        state = ScanState::Normal;
                        prev_significant = Some(quote);
                        self.bump();
                    } else {
                        self.bump();
                    }
                }
                ScanState::Template => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == '`' {
                        state = ScanState::Normal;
                        prev_significant = Some('`');
                        self.bump();
                    } else {
                        self.bump();
                    }
                }
                ScanState::LineComment => {
                    self.bump();
                    if c == '\n' {
                        state = ScanState::Normal;
                    }
                }
                ScanState::BlockComment => {
                    if c == '*' && self.peek_n(1) == Some('/') {
                        self.bump();
                        self.bump();
                        state = ScanState::Normal;
                    } else {
                        self.bump();
                    }
                }
                ScanState::Regex => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == '/' {
                        state = ScanState::Normal;
                        prev_significant = Some('/');
                        self.bump();
                    } else if c == '\n' {
                        return Err(self.error("unterminated regular expression"));
                    } else {
                        self.bump();
                    }
                }
            }
        }
        Err(self.error("unterminated block"))
    }

    fn expression_continues_after_newline(&self, previous: Option<char>) -> bool {
        if previous.is_some_and(|c| {
            matches!(
                c,
                '?' | ':'
                    | '+'
                    | '-'
                    | '*'
                    | '/'
                    | '%'
                    | '&'
                    | '|'
                    | '='
                    | ','
                    | '.'
                    | '<'
                    | '>'
                    | '!'
                    | '^'
                    | '~'
            )
        }) {
            return true;
        }
        let rest = self.source[self.pos + 1..].trim_start();
        let mut chars = rest.chars();
        let first = chars.next();
        let second = chars.next();
        if first == Some('/') && matches!(second, Some('/') | Some('*')) {
            return false;
        }
        matches!(
            first,
            Some('?')
                | Some(':')
                | Some('+')
                | Some('-')
                | Some('*')
                | Some('/')
                | Some('%')
                | Some('&')
                | Some('|')
                | Some('=')
                | Some(',')
                | Some('.')
                | Some('<')
                | Some('>')
                | Some(')')
                | Some(']')
        )
    }

    fn parse_js_until_boundary(&mut self, stop_on_comma: bool) -> Result<String> {
        let start = self.pos;
        let mut stack: Vec<char> = Vec::new();
        let mut state = ScanState::Normal;
        let mut prev_significant: Option<char> = None;

        while let Some(c) = self.peek() {
            match state {
                ScanState::Normal => {
                    if c == '/' && self.peek_n(1) == Some('/') {
                        state = ScanState::LineComment;
                        self.bump();
                        self.bump();
                        continue;
                    }
                    if c == '/' && self.peek_n(1) == Some('*') {
                        state = ScanState::BlockComment;
                        self.bump();
                        self.bump();
                        continue;
                    }
                    if c == '"' || c == '\'' {
                        state = ScanState::String(c);
                        self.bump();
                        continue;
                    }
                    if c == '`' {
                        state = ScanState::Template;
                        self.bump();
                        continue;
                    }
                    if c == '/' && slash_starts_regex(prev_significant) {
                        state = ScanState::Regex;
                        self.bump();
                        continue;
                    }
                    if stack.is_empty() {
                        if c == '\n' {
                            if self.expression_continues_after_newline(prev_significant) {
                                self.bump();
                                continue;
                            }
                            break;
                        }
                        if c == ';' || c == '}' {
                            break;
                        }
                        if stop_on_comma && c == ',' {
                            break;
                        }
                        if c == ']' {
                            break;
                        }
                    }
                    match c {
                        '(' | '[' | '{' => stack.push(c),
                        ')' => {
                            if stack.pop() != Some('(') {
                                return Err(self.error("unbalanced ')' in expression"));
                            }
                        }
                        ']' => {
                            if stack.pop() != Some('[') {
                                return Err(self.error("unbalanced ']' in expression"));
                            }
                        }
                        '}' => match stack.pop() {
                            Some('{') => {}
                            _ => return Err(self.error("unbalanced '}' in expression")),
                        },
                        _ => {}
                    }
                    if !c.is_whitespace() {
                        prev_significant = Some(c);
                    }
                    self.bump();
                }
                ScanState::String(quote) => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == quote {
                        state = ScanState::Normal;
                        prev_significant = Some(quote);
                        self.bump();
                    } else {
                        self.bump();
                    }
                }
                ScanState::Template => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == '`' {
                        state = ScanState::Normal;
                        prev_significant = Some('`');
                        self.bump();
                    } else {
                        self.bump();
                    }
                }
                ScanState::LineComment => {
                    if c == '\n' && stack.is_empty() {
                        // Leave the newline for `consume_line_terminator`; the
                        // member parser treats it as the end of the binding even
                        // though the line ended with a comment.
                        break;
                    }
                    self.bump();
                    if c == '\n' {
                        state = ScanState::Normal;
                    }
                }
                ScanState::BlockComment => {
                    if c == '*' && self.peek_n(1) == Some('/') {
                        self.bump();
                        self.bump();
                        state = ScanState::Normal;
                    } else {
                        self.bump();
                    }
                }
                ScanState::Regex => {
                    if c == '\\' {
                        self.bump();
                        self.bump();
                    } else if c == '/' {
                        state = ScanState::Normal;
                        prev_significant = Some('/');
                        self.bump();
                    } else if c == '\n' {
                        return Err(self.error("unterminated regular expression"));
                    } else {
                        self.bump();
                    }
                }
            }
        }

        if !stack.is_empty() {
            return Err(self.error("unbalanced delimiters in expression"));
        }
        let result = self.source[start..self.pos].trim().to_string();
        if self.peek() == Some(';') {
            self.bump();
        }
        Ok(result)
    }
}

#[cfg(feature = "qml-parser")]
#[derive(Debug, Clone, Copy)]
enum ScanState {
    Normal,
    String(char),
    Template,
    LineComment,
    BlockComment,
    Regex,
}

#[cfg(feature = "qml-parser")]
fn split_parameters(raw: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut start = 0usize;
    let mut depth = 0usize;
    let mut quote = None;
    let bytes = raw.as_bytes();
    let mut index = 0usize;
    while index < bytes.len() {
        let c = bytes[index] as char;
        if let Some(q) = quote {
            if c == '\\' {
                index += 2;
                continue;
            }
            if c == q {
                quote = None;
            }
            index += 1;
            continue;
        }
        match c {
            '\'' | '"' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                result.push(&raw[start..index]);
                start = index + 1;
            }
            _ => {}
        }
        index += 1;
    }
    if start < raw.len() {
        result.push(&raw[start..]);
    }
    result
}

#[cfg(feature = "qml-parser")]
fn last_identifier(segment: &str) -> Option<String> {
    let mut result = None;
    let mut current = String::new();
    for c in segment.chars() {
        if c == '_' || c == '$' || c.is_alphanumeric() {
            current.push(c);
        } else if !current.is_empty() {
            if current
                .chars()
                .next()
                .is_some_and(|c| c == '_' || c == '$' || c.is_alphabetic())
            {
                result = Some(std::mem::take(&mut current));
            } else {
                current.clear();
            }
        }
    }
    if !current.is_empty()
        && current
            .chars()
            .next()
            .is_some_and(|c| c == '_' || c == '$' || c.is_alphabetic())
    {
        result = Some(current);
    }
    result
}

#[cfg(feature = "qml-parser")]
fn is_handler_name(name: &str) -> bool {
    if let Some(rest) = name.strip_prefix("Component.") {
        return rest.starts_with("on");
    }
    name.starts_with("on") && name.chars().nth(2).is_some_and(|c| c.is_ascii_uppercase())
}

#[cfg(feature = "qml-parser")]
fn slash_starts_regex(prev: Option<char>) -> bool {
    match prev {
        None => true,
        Some(c) => matches!(
            c,
            '(' | '['
                | '{'
                | '='
                | ','
                | ':'
                | ';'
                | '!'
                | '&'
                | '|'
                | '?'
                | '+'
                | '-'
                | '*'
                | '%'
                | '^'
                | '~'
                | '<'
                | '>'
                | '\n'
        ),
    }
}

impl fmt::Display for PropertyKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
