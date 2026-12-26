#![allow(unused)]

use crate::language::token::{
    Token,
    TokenKind::{self, *},
    TokenRange,
};

const PUNCTUATION: &str = "!@#$%^&*()-+[]{}|:;,./<>?=\n";
const DOUBLE: [&str; 21] = [
    "->", "||", "&&", "<=", ">=", "==", "!=", "=>", "::", "..", "++", "--", "+=", "-=", "*=", "/=",
    "%=", "^=", "//", "??", "?:",
];
const TRIPLE: [&str; 1] = ["..."];

#[derive(Debug)]
pub struct Lexer {
    chars: Vec<char>,
    pos: i32,
    cur_char: Option<char>,
}

impl Lexer {
    pub fn new(text: &str) -> Self {
        let mut new_lexer = Self {
            chars: text.replace("\r", "\n").trim().chars().collect::<Vec<_>>(),
            pos: -1,
            cur_char: None,
        };

        new_lexer.advance();
        new_lexer
    }

    pub fn advance(&mut self) {
        self.pos += 1;

        if self.pos < self.chars.len() as i32 {
            self.cur_char = Some(self.chars[self.pos as usize])
        } else {
            self.cur_char = None
        }
    }

    pub fn get_tokens(&mut self) -> Vec<Token> {
        let mut tokens = vec![];
        let mut instr = None;

        let mut in_comment = false;
        let mut comment_start = 0;
        let mut comment_text = String::new();

        loop {
            if self.cur_char.is_none() {
                break;
            }

            // Skip tabs and spaces
            while let Some(c) = self.cur_char {
                if c == '\t' || c == ' ' {
                    self.advance();
                } else {
                    break;
                }
            }

            let start_pos = self.pos;
            let mut current_token = String::new();

            while let Some(c) = self.cur_char {
                if in_comment {
                    if c == '\n' {
                        in_comment = false;
                        comment_text = (&self.chars[comment_start..self.pos as usize])
                            .into_iter()
                            .collect::<String>();
                        tokens.push(Token {
                            kind: TokenKind::COMMENT,
                            range: TokenRange {
                                start: comment_start,
                                end: self.pos as usize,
                            },
                        })
                    } else {
                        break;
                    }
                }

                if instr.is_none() && (c == '\t' || c == ' ') {
                    break;
                }

                if instr.is_none() && PUNCTUATION.contains(c) {
                    if c == '.' && current_token.parse::<i32>().is_ok() {
                        let next_char = self.chars.get((self.pos + 1) as usize);

                        if next_char == Some(&'.') {
                            if !current_token.is_empty() {
                                tokens.push(Self::identify(&current_token, start_pos));
                                current_token.clear();
                            }
                        } else if current_token.parse::<i32>().is_ok() {
                            current_token.push(c);
                            self.advance();
                            continue;
                        }
                    }

                    if tokens.len() > 0
                        && self.pos > 1
                        && TRIPLE.contains(
                            &format!(
                                "{}{}{c}",
                                self.chars[self.pos as usize - 2],
                                self.chars[self.pos as usize - 1]
                            )
                            .as_str(),
                        )
                    {
                        tokens.pop();
                        current_token = format!(
                            "{}{}{c}",
                            self.chars[self.pos as usize - 2],
                            self.chars[self.pos as usize - 1]
                        );

                        tokens.push(Self::identify(&current_token, start_pos - 2));
                        current_token.clear();
                        break;
                    }

                    if tokens.len() > 0
                        && DOUBLE
                            .contains(&format!("{}{c}", self.chars[self.pos as usize - 1]).as_str())
                    {
                        tokens.pop();
                        current_token = format!("{}{c}", self.chars[self.pos as usize - 1]);

                        if current_token == "//" {
                            let start = self.pos as usize - 1;

                            while let Some(ch) = self.cur_char {
                                if ch == '\n' {
                                    break;
                                }
                                self.advance();
                            }

                            tokens.push(Token::new(
                                COMMENT,
                                TokenRange {
                                    start,
                                    end: self.pos as usize,
                                },
                            ));

                            if self.cur_char == Some('\n') {
                                tokens.push(Self::identify("\n", self.pos));
                            }

                            current_token.clear();
                            break;
                        }

                        tokens.push(Self::identify(&current_token, start_pos - 1));
                        current_token.clear();
                        break;
                    }

                    if !current_token.is_empty() {
                        tokens.push(Self::identify(&current_token, start_pos));
                    }

                    let mut buf = [0u8; 4];
                    let s = c.encode_utf8(&mut buf);
                    tokens.push(Self::identify(s, self.pos));

                    current_token.clear();
                    break;
                } else {
                    current_token.push(c);

                    if c == '"' || c == '\'' {
                        if let Some(s) = instr {
                            if s == c {
                                instr = None;
                            }
                        } else {
                            instr = Some(c);
                        }
                    }
                }

                self.advance();
            }

            if !current_token.is_empty() {
                tokens.push(Self::identify(&current_token, start_pos));
            }

            self.advance();
        }

        tokens
    }

    pub fn identify(text: &str, start: i32) -> Token {
        let start = start as usize;
        let end = start + text.chars().count();

        let kind = match text {
            "\n" => NEWLINE,
            "nil" => NIL,

            // Keywords
            "let" => LET,
            "const" => CONST,
            "fn" => FN,
            "return" => RETURN,
            "for" => FOR,
            "in" => IN,
            "break" => BREAK,
            "continue" => CONTINUE,
            "out" => OUT,
            "loop" => LOOP,
            "while" => WHILE,
            "if" => IF,
            "else" => ELSE,
            "class" => CLASS,
            "constructor" => CONSTRUCTOR,
            "namespace" => NAMESPACE,
            "new" => NEW,
            "is" => IS,
            "match" => MATCH,
            "using" => USING,
            "as" => AS,
            "enum" => ENUM,
            "struct" => STRUCT,
            // "interface" => INTERFACE,
            "import" => IMPORT,
            "export" => EXPORT,
            "from" => FROM,
            "extern" => EXTERN,
            "type" => TYPE,

            // Punctuation
            "(" => LPAREN, // Parenthesis ()
            ")" => RPAREN,
            "[" => LBRACK, // Brackets []
            "]" => RBRACK,
            "{" => LBRACE, // Braces {}
            "}" => RBRACE,
            "+" => PLUS,
            "-" => MINUS,
            "*" => STAR,
            "/" => SLASH,
            "%" => MOD,
            "^" => POW,
            "$" => DOLLAR,
            "#" => HASH,
            "@" => AT,
            "!" => BANG,
            "not" => BANG,
            "=" => EQUAL,
            "==" => EQ,
            ">" => GT,
            "<" => LT,
            ">=" => GE,
            "<=" => LE,
            "!=" => NEQ,
            "or" => OR,
            "||" => OR,
            "and" => AND,
            "&&" => AND,
            ":" => COLON,
            "::" => DOUBLECOLON,
            ";" => SEMI,
            "?" => QUESTION,
            "??" => DOUBLEQUESTION,
            "?:" => ELVIS,
            "~" => TILDA,
            "`" => BACKTICK,
            "|" => PIPE,
            "." => DOT,
            ".." => DOUBLEDOT,
            "," => COMMA,
            "->" => ARROW,
            "=>" => FATARROW,
            "++" => INCREMENT,
            "--" => DECREMENT,
            "+=" => ADD_SH,
            "-=" => SUB_SH,
            "*=" => MUL_SH,
            "/=" => DIV_SH,
            "%=" => MOD_SH,
            "^=" => POW_SH,
            "..." => UNPACK,

            _ => Self::identify_other(text),
        };

        Token::new(kind, TokenRange { start, end })
    }

    pub fn identify_other(text: &str) -> TokenKind {
        // Hex: 0x1F, 0xFF, etc.
        if let Some(hex) = text.strip_prefix("0x").or(text.strip_prefix("0X")) {
            if let Ok(n) = u64::from_str_radix(hex, 16) {
                return NumberLiteral(n as f64);
            }
        }

        // Octal: 0o17
        if let Some(oct) = text.strip_prefix("0o").or(text.strip_prefix("0O")) {
            if let Ok(n) = u64::from_str_radix(oct, 8) {
                return NumberLiteral(n as f64);
            }
        }

        // Binary: 0b1010
        if let Some(bin) = text.strip_prefix("0b").or(text.strip_prefix("0B")) {
            if let Ok(n) = u64::from_str_radix(bin, 2) {
                return NumberLiteral(n as f64);
            }
        }

        // Numbers
        if let Ok(x) = text.parse::<f64>() {
            if x.is_finite() {
                return NumberLiteral(x);
            }
        }

        // Numbers but with underscores (1_000_000)
        if text.starts_with(&['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
            && let Ok(x) = text.replace("_", "").parse::<f64>()
        {
            if x.is_finite() {
                return NumberLiteral(x);
            }
        }

        // Booleans
        if let Ok(x) = text.parse::<bool>() {
            return BooleanLiteral(x);
        } else if text.starts_with('"') && text.ends_with('"') {
            return StringLiteral(process_escapes(&text[1..text.len() - 1]));
        } else if text.starts_with('\'') && text.ends_with('\'') {
            return StringLiteral(process_escapes(&text[1..text.len() - 1]));
        } else if text.starts_with('`') && text.ends_with('`') {
            return StringLiteral(process_escapes(&text[1..text.len() - 1]));
        }

        Identifier
    }
}

pub fn process_escapes(s: &str) -> String {
    let mut result = String::new();
    let mut chars = s.chars().peekable();

    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }

        match chars.next() {
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some('r') => result.push('\r'),
            Some('\\') => result.push('\\'),
            Some('"') => result.push('"'),
            Some('e') => result.push('\x1B'), // ESC — for ANSI colors

            // \u{1F600} — unicode codepoint
            Some('u') => {
                if chars.next() == Some('{') {
                    let hex: String = chars.by_ref().take_while(|&c| c != '}').collect();
                    if let Ok(n) = u32::from_str_radix(&hex, 16) {
                        if let Some(ch) = char::from_u32(n) {
                            result.push(ch);
                            continue;
                        }
                    }
                    panic!("Invalid unicode escape: \\u{{{hex}}}");
                }
            }

            // \x1B — hex byte escape
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                if let Ok(n) = u8::from_str_radix(&hex, 16) {
                    result.push(n as char);
                } else {
                    panic!("Invalid hex escape: \\x{hex}");
                }
            }

            Some(c @ '0'..='7') => {
                let mut oct = String::new();
                oct.push(c);

                for _ in 0..2 {
                    if let Some(c @ '0'..='7') = chars.peek().copied() {
                        oct.push(c);
                        chars.next();
                    } else {
                        break;
                    }
                }

                if let Ok(n) = u8::from_str_radix(&oct, 8) {
                    result.push(n as char);
                }
            }

            Some(c) => {
                result.push('\\');
                result.push(c);
            }
            None => result.push('\\'),
        }
    }

    result
}
