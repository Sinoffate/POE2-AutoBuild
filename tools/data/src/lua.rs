//! Reads the tables in Path of Building's Lua data files.
//!
//! It is not a Lua interpreter and runs nothing. It reads literal tables, strings and numbers, and
//! steps over everything else (function bodies, calls, sums), which becomes `Lua::Other`.

#[derive(Clone, Debug, PartialEq)]
pub enum Lua {
    Str(String),
    Num(f64),
    Bool(bool),
    Table(Table),
    Other,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// `key = value` and `["key"] = value`, in the order of the file. Number keys are written out.
    pub fields: Vec<(String, Lua)>,
    /// Values without a key.
    pub list: Vec<Lua>,
}

impl Lua {
    pub fn table(&self) -> Option<&Table> {
        if let Lua::Table(t) = self { Some(t) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let Lua::Str(s) = self { Some(s) } else { None }
    }
    pub fn num(&self) -> Option<f64> {
        if let Lua::Num(n) = self { Some(*n) } else { None }
    }
}

impl Table {
    pub fn get(&self, key: &str) -> Option<&Lua> {
        self.fields.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
    pub fn str(&self, key: &str) -> &str {
        self.get(key).and_then(Lua::str).unwrap_or_default()
    }
    pub fn num(&self, key: &str) -> f64 {
        self.get(key).and_then(Lua::num).unwrap_or_default()
    }
    pub fn flag(&self, key: &str) -> bool {
        self.get(key) == Some(&Lua::Bool(true))
    }
    /// The table under a key, empty when there is none.
    pub fn table(&self, key: &str) -> &Table {
        static NONE: Table = Table { fields: vec![], list: vec![] };
        self.get(key).and_then(Lua::table).unwrap_or(&NONE)
    }
    pub fn strings(&self) -> impl Iterator<Item = &str> {
        self.list.iter().filter_map(Lua::str)
    }
}

/// The entries of a data file: those of the table it returns, or each `name["key"] = { … }` in it.
pub fn entries(text: &str) -> Result<Vec<(String, Table)>, String> {
    let tokens = tokens(text)?;
    let mut p = Parser { tokens: &tokens, at: 0 };
    let mut found = vec![];
    while p.at < tokens.len() {
        match &tokens[p.at..] {
            [Token::Word("return"), Token::Mark('{'), ..] => {
                p.at += 1;
                let t = p.table()?;
                found.extend(t.fields.into_iter().filter_map(|(k, v)| if let Lua::Table(t) = v { Some((k, t)) } else { None }));
            }
            [Token::Word(_), Token::Mark('['), Token::Str(key), Token::Mark(']'), Token::Mark('='), Token::Mark('{'), ..] => {
                p.at += 5;
                let t = p.table()?;
                found.push((key.clone(), t));
            }
            _ => p.at += 1,
        }
    }
    Ok(found)
}

/// The values without a key in the table that a file returns.
pub fn list(text: &str) -> Result<Vec<Lua>, String> {
    Ok(returned(text)?.list)
}

/// The table that a file returns.
pub fn returned(text: &str) -> Result<Table, String> {
    let tokens = tokens(text)?;
    let start = tokens.windows(2).position(|t| *t == [Token::Word("return"), Token::Mark('{')]).ok_or("it returns no table")?;
    Parser { tokens: &tokens, at: start + 1 }.table()
}

#[derive(Debug, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Str(String),
    Num(f64),
    Mark(char),
}

fn tokens(text: &str) -> Result<Vec<Token<'_>>, String> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    let until = |from: usize, end: &str| text[from..].find(end).map(|n| from + n);
    while i < b.len() {
        match b[i] {
            c if c.is_ascii_whitespace() => i += 1,
            b'-' if b.get(i + 1) == Some(&b'-') => {
                let end = if text[i + 2..].starts_with("[[") { until(i, "]]").map(|n| n + 2) } else { until(i, "\n") };
                i = end.unwrap_or(b.len());
            }
            b'[' if b.get(i + 1) == Some(&b'[') => {
                let end = until(i, "]]").ok_or("a long string without an end")?;
                out.push(Token::Str(text[i + 2..end].to_owned()));
                i = end + 2;
            }
            q @ (b'"' | b'\'') => {
                let (s, end) = string(text, i + 1, q)?;
                out.push(Token::Str(s));
                i = end;
            }
            c if c.is_ascii_digit() => {
                let end = (i..b.len()).find(|n| !(b[*n].is_ascii_alphanumeric() || b[*n] == b'.')).unwrap_or(b.len());
                let n = &text[i..end];
                let value = match n.strip_prefix("0x") {
                    Some(hex) => u64::from_str_radix(hex, 16).ok().map(|n| n as f64),
                    None => n.parse().ok(),
                };
                out.push(Token::Num(value.ok_or_else(|| format!("{n} is not a number"))?));
                i = end;
            }
            c if c.is_ascii_alphabetic() || c == b'_' => {
                let end = (i..b.len()).find(|n| !(b[*n].is_ascii_alphanumeric() || b[*n] == b'_')).unwrap_or(b.len());
                out.push(Token::Word(&text[i..end]));
                i = end;
            }
            _ => {
                let c = text[i..].chars().next().expect("not at the end");
                out.push(Token::Mark(c));
                i += c.len_utf8();
            }
        }
    }
    Ok(out)
}

/// A quoted string that starts at `i`, and where it ends.
fn string(text: &str, mut i: usize, quote: u8) -> Result<(String, usize), String> {
    let mut out = String::new();
    loop {
        let c = text[i..].chars().next().ok_or("a string without an end")?;
        i += c.len_utf8();
        if c == quote as char {
            return Ok((out, i));
        }
        if c != '\\' {
            out.push(c);
            continue;
        }
        let c = text[i..].chars().next().ok_or("a string without an end")?;
        i += c.len_utf8();
        out.push(match c {
            'n' => '\n',
            't' => '\t',
            'r' => '\r',
            '\\' | '"' | '\'' | '\n' => c,
            _ => return Err(format!("\\{c} in a string")),
        });
    }
}

struct Parser<'a> {
    tokens: &'a [Token<'a>],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Result<&Token<'_>, String> {
        self.tokens.get(self.at).ok_or_else(|| "a table without an end".into())
    }
    fn is(&self, c: char) -> bool {
        self.tokens.get(self.at) == Some(&Token::Mark(c))
    }

    /// One value, up to the comma or bracket after it.
    fn value(&mut self) -> Result<Lua, String> {
        let first = match self.peek()? {
            Token::Mark('{') => Lua::Table(self.table()?),
            Token::Str(s) => {
                let s = Lua::Str(s.clone());
                self.at += 1;
                s
            }
            Token::Num(n) => {
                let n = Lua::Num(*n);
                self.at += 1;
                n
            }
            Token::Word(w @ ("true" | "false")) => {
                let b = Lua::Bool(*w == "true");
                self.at += 1;
                b
            }
            Token::Mark('-') if matches!(self.tokens.get(self.at + 1), Some(Token::Num(_))) => {
                let Token::Num(n) = self.tokens[self.at + 1] else { unreachable!("just looked") };
                self.at += 2;
                Lua::Num(-n)
            }
            _ => Lua::Other,
        };
        if self.ended()? {
            return Ok(first);
        }
        // Something to work out rather than a literal. Step over it.
        while !self.ended()? {
            self.skip()?;
        }
        Ok(Lua::Other)
    }

    fn ended(&self) -> Result<bool, String> {
        if self.at == self.tokens.len() {
            return Ok(true);
        }
        Ok(matches!(self.peek()?, Token::Mark(',' | ';' | '}' | ')' | ']') | Token::Word("end" | "return" | "local")))
    }

    /// Steps over one token, or over everything up to the end of the bracket or function it opens.
    fn skip(&mut self) -> Result<(), String> {
        let t = self.peek()?;
        let function = *t == Token::Word("function");
        let bracket = matches!(t, Token::Mark('(' | '{' | '['));
        self.at += 1;
        let mut depth = usize::from(function || bracket);
        while depth > 0 {
            match self.peek()? {
                // `for` and `while` open with their `do`.
                Token::Word("function" | "if" | "do") if function => depth += 1,
                Token::Word("end") if function => depth -= 1,
                Token::Mark('(' | '{' | '[') if bracket => depth += 1,
                Token::Mark(')' | '}' | ']') if bracket => depth -= 1,
                _ => (),
            }
            self.at += 1;
        }
        Ok(())
    }

    /// The table that opens here.
    fn table(&mut self) -> Result<Table, String> {
        self.at += 1;
        let mut t = Table::default();
        while !self.is('}') {
            match &self.tokens[self.at..] {
                [Token::Mark(',' | ';'), ..] => self.at += 1,
                [Token::Word(k), Token::Mark('='), ..] => {
                    let k = (*k).to_owned();
                    self.at += 2;
                    let v = self.value()?;
                    t.fields.push((k, v));
                }
                [Token::Mark('['), Token::Str(_) | Token::Num(_), Token::Mark(']'), Token::Mark('='), ..] => {
                    let k = match &self.tokens[self.at + 1] {
                        Token::Str(s) => s.clone(),
                        Token::Num(n) => n.to_string(),
                        _ => unreachable!("just looked"),
                    };
                    self.at += 4;
                    let v = self.value()?;
                    t.fields.push((k, v));
                }
                // A key such as `[SkillType.Attack]`.
                [Token::Mark('['), ..] => {
                    self.skip()?;
                    if !self.is('=') {
                        return Err("a table key without a value".into());
                    }
                    self.at += 1;
                    self.value()?;
                }
                _ => {
                    let from = self.at;
                    let v = self.value()?;
                    if self.at == from {
                        return Err(format!("{:?} inside a table", self.peek()?));
                    }
                    t.list.push(v);
                }
            }
        }
        self.at += 1;
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_table_a_file_returns() {
        let e = entries("-- A comment { \nreturn {\n [\"a b\"] = { type = \"Prefix\", \"+(1-2) \\\"to\\\" Life\", level = -3, [691932474] = { 'x' }, on = true, },\n}").unwrap();
        assert_eq!(e.len(), 1);
        let (k, t) = &e[0];
        assert_eq!(k, "a b");
        assert_eq!((t.str("type"), t.num("level"), t.flag("on")), ("Prefix", -3.0, true));
        assert_eq!(t.strings().collect::<Vec<_>>(), ["+(1-2) \"to\" Life"]);
        assert_eq!(t.table("691932474").strings().collect::<Vec<_>>(), ["x"]);
    }

    #[test]
    fn steps_over_code() {
        let text = r#"local skills, mod = ...
            skills["One"] = {
                name = "One",
                types = { [SkillType.Attack] = true, [SkillType.Area] = true },
                run = function(a, b)
                    for i = 1, 3 do if a then b = { 1 } elseif b then a = 2 end end
                    while a do a = nil end
                    return a
                end,
                base = { mod("Speed", "INC", -5, nil, 0, bit.bor(1, 2)), 2 * 3, },
                last = 7,
            }
            skills["Two"] = { name = "Two" }"#;
        let e = entries(text).unwrap();
        assert_eq!(e.iter().map(|(k, t)| (k.as_str(), t.str("name"), t.num("last"))).collect::<Vec<_>>(), [("One", "One", 7.0), ("Two", "Two", 0.0)]);
        assert_eq!(e[0].1.table("base").list, [Lua::Other, Lua::Other]);
    }

    #[test]
    fn reads_a_list() {
        assert_eq!(list("return {\n-- one\n[[\nA \"b\"\n]],[[c]], { x = 1 }}").unwrap()[..2], [Lua::Str("\nA \"b\"\n".into()), Lua::Str("c".into())]);
    }

    #[test]
    fn says_so_when_a_file_is_cut_short() {
        assert!(entries("return { [\"a\"] = { name = \"x\"").is_err());
        assert!(entries("return { [\"a\"] = { name = \"x").is_err());
    }
}
