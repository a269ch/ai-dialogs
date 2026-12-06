use regex::Regex;
use std::sync::LazyLock;
use unicode_width::UnicodeWidthStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeTokenKind {
    Text,
    Keyword,
    String,
    Number,
    Comment,
}

pub static RE_INLINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (\[(?P<link_text>[^\]]+)\]\((?P<link_url>[^)]+)\)) |
        (`(?P<code>[^`]+)`) |
        (\*\*(?P<bold>[^*]+)\*\*) |
        (__([^_]+)__) |
        (~~(?P<strike>[^~]+)~~) |
        (\*(?P<italic>[^*]+)\*)
        ",
    )
    .unwrap()
});

pub fn keywords_for_lang(lang: &str) -> &'static [&'static str] {
    match lang.to_lowercase().as_str() {
        "rust" | "rs" => &[
            "fn", "let", "mut", "struct", "enum", "impl", "trait", "pub", "use", "mod", "match",
            "if", "else", "for", "while", "loop", "return", "where", "async", "await", "self",
            "Self", "const", "static", "type", "ref",
        ],
        "python" | "py" => &[
            "def", "class", "import", "from", "return", "if", "elif", "else", "for", "while", "in",
            "is", "not", "and", "or", "try", "except", "finally", "with", "as", "lambda", "yield",
            "async", "await", "None", "True", "False",
        ],
        "javascript" | "js" | "jsx" | "typescript" | "ts" | "tsx" => &[
            "function",
            "const",
            "let",
            "var",
            "return",
            "if",
            "else",
            "for",
            "while",
            "import",
            "export",
            "from",
            "class",
            "extends",
            "async",
            "await",
            "new",
            "this",
            "typeof",
            "instanceof",
            "null",
            "undefined",
            "true",
            "false",
        ],
        "sh" | "bash" | "zsh" => &[
            "if", "then", "else", "elif", "fi", "for", "in", "do", "done", "case", "esac", "echo",
            "exit", "return", "export", "local", "source",
        ],
        "json" | "jsonc" | "yaml" | "yml" | "toml" => {
            &["true", "false", "null", "True", "False", "None"]
        }
        "go" => &[
            "package",
            "import",
            "func",
            "var",
            "const",
            "type",
            "struct",
            "interface",
            "map",
            "chan",
            "if",
            "else",
            "switch",
            "case",
            "for",
            "range",
            "return",
            "defer",
            "go",
            "select",
            "break",
            "continue",
            "true",
            "false",
            "nil",
        ],
        "java" | "kotlin" | "kt" | "csharp" | "cs" | "swift" => &[
            "public",
            "private",
            "protected",
            "static",
            "final",
            "class",
            "interface",
            "enum",
            "extends",
            "implements",
            "new",
            "return",
            "if",
            "else",
            "for",
            "while",
            "switch",
            "case",
            "break",
            "continue",
            "void",
            "int",
            "long",
            "float",
            "double",
            "boolean",
            "string",
            "true",
            "false",
            "null",
            "this",
            "super",
            "fun",
            "val",
            "var",
            "let",
            "func",
            "guard",
            "import",
            "package",
            "try",
            "catch",
            "throw",
            "throws",
            "async",
            "await",
        ],
        "c" | "h" | "cpp" | "c++" | "cc" | "hpp" => &[
            "include",
            "define",
            "if",
            "ifdef",
            "ifndef",
            "endif",
            "else",
            "elif",
            "int",
            "char",
            "float",
            "double",
            "void",
            "bool",
            "true",
            "false",
            "struct",
            "class",
            "enum",
            "namespace",
            "using",
            "const",
            "static",
            "return",
            "for",
            "while",
            "do",
            "switch",
            "case",
            "break",
            "continue",
            "new",
            "delete",
            "public",
            "private",
            "protected",
            "template",
            "typename",
            "auto",
            "nullptr",
        ],
        "sql" => &[
            "select",
            "from",
            "where",
            "insert",
            "into",
            "values",
            "update",
            "set",
            "delete",
            "create",
            "table",
            "alter",
            "drop",
            "join",
            "left",
            "right",
            "inner",
            "outer",
            "on",
            "as",
            "and",
            "or",
            "not",
            "null",
            "true",
            "false",
            "group",
            "by",
            "order",
            "having",
            "limit",
            "offset",
            "primary",
            "key",
            "foreign",
            "references",
        ],
        "ruby" | "rb" => &[
            "def", "class", "module", "end", "if", "elsif", "else", "unless", "case", "when",
            "while", "until", "for", "in", "do", "return", "yield", "begin", "rescue", "ensure",
            "require", "include", "true", "false", "nil", "self",
        ],
        "php" => &[
            "function",
            "class",
            "interface",
            "trait",
            "public",
            "private",
            "protected",
            "static",
            "const",
            "new",
            "return",
            "if",
            "else",
            "elseif",
            "foreach",
            "as",
            "while",
            "for",
            "try",
            "catch",
            "throw",
            "namespace",
            "use",
            "true",
            "false",
            "null",
        ],
        _ => &[
            "if", "else", "for", "while", "return", "function", "const", "let", "var", "class",
            "def", "import", "from", "true", "false", "null", "None", "True", "False", "fn", "pub",
            "struct", "enum", "impl", "use",
        ],
    }
}

pub fn tokenize_code_line<'a>(line: &'a str, lang: &str) -> Vec<(CodeTokenKind, &'a str)> {
    let lang = lang.to_ascii_lowercase();
    if matches!(
        lang.as_str(),
        "text" | "plaintext" | "plain" | "txt" | "output"
    ) {
        return vec![(CodeTokenKind::Text, line)];
    }
    let keywords = keywords_for_lang(&lang);
    let mut tokens = Vec::new();
    let mut index = 0;

    while index < line.len() {
        let rest = &line[index..];
        if rest.starts_with("/*") || rest.starts_with("<!--") && is_comment_start(rest, &lang) {
            let end = if rest.starts_with("/*") {
                rest.find("*/").map(|offset| offset + 2)
            } else {
                rest.find("-->").map(|offset| offset + 3)
            }
            .unwrap_or(rest.len());
            tokens.push((CodeTokenKind::Comment, &rest[..end]));
            index += end;
            if end == rest.len() {
                break;
            }
            continue;
        }
        if is_comment_start(rest, &lang) {
            tokens.push((CodeTokenKind::Comment, rest));
            break;
        }

        let ch = rest.chars().next().expect("non-empty code remainder");
        if matches!(ch, '"' | '\'' | '`')
            && let Some(end) = quoted_end(line, index, ch)
        {
            tokens.push((CodeTokenKind::String, &line[index..end]));
            index = end;
            continue;
        }

        if ch.is_ascii_digit() {
            let end = rest
                .char_indices()
                .take_while(|(_, c)| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'))
                .map(|(offset, c)| offset + c.len_utf8())
                .last()
                .unwrap_or(ch.len_utf8());
            tokens.push((CodeTokenKind::Number, &line[index..index + end]));
            index += end;
            continue;
        }

        if ch.is_alphanumeric() || matches!(ch, '_' | '$') {
            let end = rest
                .char_indices()
                .take_while(|(_, c)| c.is_alphanumeric() || matches!(c, '_' | '$'))
                .map(|(offset, c)| offset + c.len_utf8())
                .last()
                .unwrap_or(ch.len_utf8());
            let word = &line[index..index + end];
            let kind = if keywords.contains(&word) {
                CodeTokenKind::Keyword
            } else {
                CodeTokenKind::Text
            };
            tokens.push((kind, word));
            index += end;
            continue;
        }

        let end = index + ch.len_utf8();
        tokens.push((CodeTokenKind::Text, &line[index..end]));
        index = end;
    }

    tokens
}

fn is_comment_start(rest: &str, lang: &str) -> bool {
    if rest.starts_with("//") || rest.starts_with("/*") {
        return true;
    }
    if rest.starts_with("<!--") {
        return matches!(lang, "html" | "xml" | "svg");
    }
    if rest.starts_with("--") {
        return lang == "sql";
    }
    if rest.starts_with('#') {
        return matches!(
            lang,
            "python" | "py" | "sh" | "bash" | "zsh" | "yaml" | "yml" | "toml" | "ruby" | "rb"
        );
    }
    false
}

fn quoted_end(line: &str, start: usize, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (offset, ch) in line[start + quote.len_utf8()..].char_indices() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == quote {
            return Some(start + quote.len_utf8() + offset + ch.len_utf8());
        }
    }
    None
}

pub fn is_table_separator(line: &str) -> bool {
    let clean = line.replace(['|', '-', ':', ' '], "");
    clean.is_empty()
}

pub fn compute_table_widths(rows: &[Vec<String>]) -> Vec<usize> {
    if rows.is_empty() {
        return Vec::new();
    }
    let num_cols = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    if num_cols == 0 {
        return Vec::new();
    }

    let mut col_widths = vec![0; num_cols];
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            let w = UnicodeWidthStr::width(cell.as_str());
            if w > col_widths[i] {
                col_widths[i] = w;
            }
        }
    }
    col_widths
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keywords_for_lang() {
        assert!(keywords_for_lang("rust").contains(&"fn"));
        assert!(keywords_for_lang("rs").contains(&"impl"));
        assert!(keywords_for_lang("python").contains(&"def"));
        assert!(keywords_for_lang("json").contains(&"true"));
        assert!(keywords_for_lang("unknown").contains(&"return"));
    }

    #[test]
    fn tokenizes_code_strings_numbers_comments_and_keywords() {
        let tokens = tokenize_code_line(r#"{"ok": true, "count": 42} // done"#, "jsonc");
        assert!(tokens.contains(&(CodeTokenKind::String, "\"ok\"")));
        assert!(tokens.contains(&(CodeTokenKind::Keyword, "true")));
        assert!(tokens.contains(&(CodeTokenKind::Number, "42")));
        assert!(tokens.contains(&(CodeTokenKind::Comment, "// done")));
        assert_eq!(
            tokenize_code_line("plain words and 42", "text"),
            vec![(CodeTokenKind::Text, "plain words and 42")]
        );
    }

    #[test]
    fn test_is_table_separator() {
        assert!(is_table_separator("|---|---|"));
        assert!(is_table_separator("|:---|---:|"));
        assert!(!is_table_separator("| a | b |"));
    }

    #[test]
    fn test_compute_table_widths() {
        let rows = vec![
            vec!["Short".to_string(), "Much longer text".to_string()],
            vec!["Longer word".to_string(), "Tiny".to_string()],
        ];
        let widths = compute_table_widths(&rows);
        assert_eq!(widths, vec![11, 16]);
    }
}
