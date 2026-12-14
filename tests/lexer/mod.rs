#![allow(dead_code)]

#[derive(Debug, Clone, PartialEq)]
pub struct Comment {
    pub line: usize,
    pub text: String,
    pub alone_on_its_line: bool,
}

#[derive(Debug, Default)]
pub struct Lexed {
    pub comments: Vec<Comment>,
    pub unsafe_lines: Vec<usize>,
    pub doc_attribute_lines: Vec<usize>,
    pub strings: Vec<String>,
    pub tokens: Vec<Token>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub line: usize,
    pub text: String,
}

pub fn lex(source: &str) -> Result<Lexed, String> {
    let mut lexer = Lexer {
        chars: source.chars().collect(),
        at: 0,
        line: 1,
        code_on_this_line: false,
        last_tokens: Vec::new(),
        found: Lexed::default(),
    };
    lexer.read_all()?;
    Ok(lexer.found)
}

struct Lexer {
    chars: Vec<char>,
    at: usize,
    line: usize,
    code_on_this_line: bool,
    last_tokens: Vec<String>,
    found: Lexed,
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.at + ahead).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let next = self.peek(0)?;
        self.at += 1;
        if next == '\n' {
            self.line += 1;
            self.code_on_this_line = false;
        }
        Some(next)
    }

    fn bump_or_fail(&mut self, started_on: usize, what: &str) -> Result<char, String> {
        self.bump().ok_or_else(|| format!("{started_on}: {what} never ends"))
    }

    fn read_all(&mut self) -> Result<(), String> {
        while let Some(next) = self.peek(0) {
            match (next, self.peek(1)) {
                (c, _) if c.is_whitespace() => {
                    self.bump();
                }
                ('/', Some('/')) => self.line_comment(),
                ('/', Some('*')) => self.block_comment()?,
                ('"', _) => {
                    self.code_on_this_line = true;
                    self.bump();
                    self.string()?;
                }
                ('\'', _) => {
                    self.code_on_this_line = true;
                    self.quote()?;
                }
                (c, _) if c.is_alphabetic() || c == '_' => {
                    self.code_on_this_line = true;
                    self.word()?;
                }
                (c, _) if c.is_ascii_digit() => {
                    self.code_on_this_line = true;
                    while self.peek(0).is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        self.bump();
                    }
                }
                (c, _) => {
                    self.code_on_this_line = true;
                    self.bump();
                    self.remember_token(c.to_string());
                }
            }
        }
        Ok(())
    }

    fn remember_token(&mut self, token: String) {
        self.found.tokens.push(Token { line: self.line, text: token.clone() });
        self.last_tokens.push(token);
        if self.last_tokens.len() > 3 {
            self.last_tokens.remove(0);
        }
    }

    fn line_comment(&mut self) {
        let line = self.line;
        let alone_on_its_line = !self.code_on_this_line;
        let mut text = String::new();
        while let Some(c) = self.peek(0).filter(|&c| c != '\n') {
            text.push(c);
            self.bump();
        }
        self.found.comments.push(Comment { line, text, alone_on_its_line });
    }

    fn block_comment(&mut self) -> Result<(), String> {
        let line = self.line;
        let alone_on_its_line = !self.code_on_this_line;
        let mut text = String::new();
        let mut depth = 0;
        loop {
            match (self.peek(0), self.peek(1)) {
                (Some('/'), Some('*')) => {
                    depth += 1;
                    text.push_str("/*");
                    self.at += 2;
                }
                (Some('*'), Some('/')) => {
                    depth -= 1;
                    text.push_str("*/");
                    self.at += 2;
                    if depth == 0 {
                        break;
                    }
                }
                _ => text.push(self.bump_or_fail(line, "block comment")?),
            }
        }
        self.found.comments.push(Comment { line, text, alone_on_its_line });
        Ok(())
    }

    fn string(&mut self) -> Result<(), String> {
        let line = self.line;
        let mut content = String::new();
        loop {
            match self.bump_or_fail(line, "string")? {
                '"' => break,
                '\\' => {
                    content.push('\\');
                    content.push(self.bump_or_fail(line, "string")?);
                }
                c => content.push(c),
            }
        }
        self.found.strings.push(content);
        Ok(())
    }

    fn raw_string(&mut self, hashes: usize) -> Result<(), String> {
        let line = self.line;
        self.at += hashes + 1;
        let closing: String = std::iter::once('"').chain(std::iter::repeat_n('#', hashes)).collect();
        let mut content = String::new();
        while !content.ends_with(&closing) {
            content.push(self.bump_or_fail(line, "raw string")?);
        }
        content.truncate(content.len() - closing.len());
        self.found.strings.push(content);
        Ok(())
    }

    fn quote(&mut self) -> Result<(), String> {
        let line = self.line;
        match (self.peek(1), self.peek(2)) {
            (Some('\\'), _) => {
                self.at += 3;
                while self.bump_or_fail(line, "char literal")? != '\'' {}
            }
            (Some(c), Some('\'')) if c != '\n' => self.at += 3,
            _ => self.at += 1,
        }
        Ok(())
    }

    fn word(&mut self) -> Result<(), String> {
        let mut word = String::new();
        while let Some(c) = self.peek(0).filter(|&c| c.is_alphanumeric() || c == '_') {
            word.push(c);
            self.bump();
        }
        let hashes = (0..).take_while(|&n| self.peek(n) == Some('#')).count();
        match (word.as_str(), self.peek(0), self.peek(hashes)) {
            ("r" | "br" | "cr", _, Some('"')) => return self.raw_string(hashes),
            ("b" | "c", Some('"'), _) => {
                self.bump();
                return self.string();
            }
            ("b", Some('\''), _) => return self.quote(),
            ("unsafe", _, _) => self.found.unsafe_lines.push(self.line),
            ("doc", _, _) if self.follows_attribute_opening() => self.found.doc_attribute_lines.push(self.line),
            _ => {}
        }
        self.remember_token(word);
        Ok(())
    }

    fn follows_attribute_opening(&self) -> bool {
        let tokens: Vec<&str> = self.last_tokens.iter().map(String::as_str).collect();
        tokens.ends_with(&["#", "["]) || tokens.ends_with(&["#", "!", "["])
    }
}
