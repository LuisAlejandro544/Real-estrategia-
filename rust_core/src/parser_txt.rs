//! rust_core/src/parser_txt.rs
//!
//! Propósito y lógica:
//! Parser léxico y sintáctico recursivo para los archivos moddeables `.txt` del juego:
//! `gui/*.txt`, `common/*.txt`, `data/provinces.txt` y `data/adjacency.txt`.
//! Soporta comentarios `#`, bloques anidados `clave = { ... }`, listas de números/textos
//! y cadenas entrecomilladas UTF-8.

#[derive(Debug, Clone, PartialEq)]
pub enum TxtValue {
    Atom(String),
    Block(Vec<TxtEntry>),
    List(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct TxtEntry {
    pub key: String,
    pub value: TxtValue,
}

impl TxtValue {
    pub fn as_block(&self) -> Option<&[TxtEntry]> {
        match self {
            TxtValue::Block(entries) => Some(entries),
            _ => None,
        }
    }

    pub fn as_atom(&self) -> Option<&str> {
        match self {
            TxtValue::Atom(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[String]> {
        match self {
            TxtValue::List(items) => Some(items),
            _ => None,
        }
    }
}

pub fn block_get<'a>(entries: &'a [TxtEntry], key: &str) -> Option<&'a TxtValue> {
    entries.iter().find(|e| e.key == key).map(|e| &e.value)
}

pub fn block_str<'a>(entries: &'a [TxtEntry], key: &str) -> Option<&'a str> {
    block_get(entries, key).and_then(|v| v.as_atom())
}

pub fn block_f32(entries: &[TxtEntry], key: &str, default: f32) -> f32 {
    block_str(entries, key)
        .and_then(|s| s.parse::<f32>().ok())
        .unwrap_or(default)
}

pub fn block_u32(entries: &[TxtEntry], key: &str, default: u32) -> u32 {
    block_str(entries, key)
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(default)
}

pub fn block_i32(entries: &[TxtEntry], key: &str, default: i32) -> i32 {
    block_str(entries, key)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(default)
}

pub fn block_bool(entries: &[TxtEntry], key: &str, default: bool) -> bool {
    match block_str(entries, key) {
        Some("yes") | Some("true") | Some("1") => true,
        Some("no") | Some("false") | Some("0") => false,
        _ => default,
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Ident(String),
    Quoted(String),
    Eq,
    LBrace,
    RBrace,
}

fn tokenize(input: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = input.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if c == '#' {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if c == '=' {
            tokens.push(Token::Eq);
            i += 1;
            continue;
        }
        if c == '{' {
            tokens.push(Token::LBrace);
            i += 1;
            continue;
        }
        if c == '}' {
            tokens.push(Token::RBrace);
            i += 1;
            continue;
        }
        if c == '"' {
            i += 1;
            let mut s = String::new();
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                    let escaped = match chars[i] {
                        'n' => '\n',
                        't' => '\t',
                        'r' => '\r',
                        other => other,
                    };
                    s.push(escaped);
                } else {
                    s.push(chars[i]);
                }
                i += 1;
            }
            if i < chars.len() && chars[i] == '"' {
                i += 1;
            }
            tokens.push(Token::Quoted(s));
            continue;
        }
        let mut ident = String::new();
        while i < chars.len() {
            let ch = chars[i];
            if ch.is_whitespace() || ch == '=' || ch == '{' || ch == '}' || ch == '#' || ch == '"' {
                break;
            }
            ident.push(ch);
            i += 1;
        }
        if !ident.is_empty() {
            tokens.push(Token::Ident(ident));
        }
    }
    tokens
}

pub fn parse_txt(input: &str) -> Result<Vec<TxtEntry>, String> {
    let tokens = tokenize(input);
    let mut pos = 0usize;
    parse_entries(&tokens, &mut pos, false)
}

fn parse_entries(tokens: &[Token], pos: &mut usize, stop_at_rbrace: bool) -> Result<Vec<TxtEntry>, String> {
    let mut entries = Vec::new();
    while *pos < tokens.len() {
        if stop_at_rbrace && tokens[*pos] == Token::RBrace {
            *pos += 1;
            return Ok(entries);
        }
        let key = match &tokens[*pos] {
            Token::Ident(s) | Token::Quoted(s) => s.clone(),
            other => return Err(format!("Se esperaba clave en .txt, encontrado {other:?}")),
        };
        *pos += 1;
        if *pos >= tokens.len() || tokens[*pos] != Token::Eq {
            return Err(format!("Se esperaba '=' después de '{key}'"));
        }
        *pos += 1;
        if *pos >= tokens.len() {
            return Err(format!("Falta valor después de '{key} ='"));
        }
        let value = match &tokens[*pos] {
            Token::Ident(v) | Token::Quoted(v) => {
                *pos += 1;
                TxtValue::Atom(v.clone())
            }
            Token::LBrace => {
                *pos += 1;
                parse_brace_body(tokens, pos)?
            }
            other => return Err(format!("Valor inesperado para '{key}': {other:?}")),
        };
        entries.push(TxtEntry { key, value });
    }
    if stop_at_rbrace {
        return Err("Bloque '{' sin cierre '}'".to_string());
    }
    Ok(entries)
}

fn parse_brace_body(tokens: &[Token], pos: &mut usize) -> Result<TxtValue, String> {
    // Bloque vacío `{ }`
    if *pos < tokens.len() && tokens[*pos] == Token::RBrace {
        *pos += 1;
        return Ok(TxtValue::List(Vec::new()));
    }
    // Detectar si contiene pares `k = v` (Block) o solo valores escalares (List)
    let is_block = *pos + 1 < tokens.len() && tokens[*pos + 1] == Token::Eq;
    if is_block {
        Ok(TxtValue::Block(parse_entries(tokens, pos, true)?))
    } else {
        let mut list = Vec::new();
        while *pos < tokens.len() {
            match &tokens[*pos] {
                Token::RBrace => {
                    *pos += 1;
                    return Ok(TxtValue::List(list));
                }
                Token::Ident(v) | Token::Quoted(v) => {
                    list.push(v.clone());
                    *pos += 1;
                }
                other => return Err(format!("Elemento inesperado dentro de lista: {other:?}")),
            }
        }
        Err("Lista '{' sin cierre '}'".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested_gui_and_lists() {
        let sample = r#"
            # Comentario de prueba
            screen = {
                id = "campaign"
                show_globe = yes
                button = {
                    id = "btn_next"
                    text = "SIG. TURNO"
                    color = { 176 132 42 255 }
                }
            }
        "#;
        let root = parse_txt(sample).unwrap();
        assert_eq!(root.len(), 1);
        let scr = root[0].value.as_block().unwrap();
        assert_eq!(block_str(scr, "id"), Some("campaign"));
        assert!(block_bool(scr, "show_globe", false));
        let btn = block_get(scr, "button").unwrap().as_block().unwrap();
        assert_eq!(block_str(btn, "text"), Some("SIG. TURNO"));
        let col = block_get(btn, "color").unwrap().as_list().unwrap();
        assert_eq!(col, &["176", "132", "42", "255"]);
    }

    #[test]
    fn unescapes_newlines_in_quoted_strings() {
        let sample = r#"label = { text = "Línea 1\nLínea 2" }"#;
        let root = parse_txt(sample).unwrap();
        let blk = root[0].value.as_block().unwrap();
        assert_eq!(block_str(blk, "text"), Some("Línea 1\nLínea 2"));
    }
}
