use plugin_abi::idl::hooks::SemanticEvalInput;

pub(crate) fn pyproject_of<'a>(input: &SemanticEvalInput<'a>) -> Option<&'a str> {
    input
        .package_manifests
        .iter()
        .find(|(name, _)| name.ends_with("pyproject.toml"))
        .map(|(_, text)| text.as_str())
}

pub(crate) fn strip_toml_comment(line: &str) -> &str {
    let mut in_str = false;
    let mut quote = ' ';
    for (idx, ch) in line.char_indices() {
        if in_str {
            if ch == quote {
                in_str = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_str = true;
            quote = ch;
        } else if ch == '#' {
            return &line[..idx];
        }
    }
    line
}

pub(crate) fn unquote_toml_key(key: &str) -> String {
    let k = key.trim();
    let k = k
        .strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .or_else(|| k.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
        .unwrap_or(k);
    k.trim().to_string()
}

pub(crate) fn unquote_value(value: &str) -> String {
    let v = value.trim().trim_end_matches(',').trim();
    for quote in ['"', '\''] {
        if let Some(inner) = v.strip_prefix(quote) {
            return inner.split(quote).next().unwrap_or("").to_string();
        }
    }
    v.to_string()
}

pub(crate) fn gather_value(lines: &[&str], mut idx: usize, first: &str) -> (String, usize) {
    let open = first.trim_start().chars().next();
    if open != Some('[') && open != Some('{') {
        return (first.trim().to_string(), idx);
    }
    let mut text = first.trim().to_string();
    loop {
        let mut depth = 0i32;
        let mut in_str = false;
        let mut quote = ' ';
        for ch in text.chars() {
            if in_str {
                if ch == quote {
                    in_str = false;
                }
            } else if ch == '"' || ch == '\'' {
                in_str = true;
                quote = ch;
            } else if ch == '[' || ch == '{' {
                depth += 1;
            } else if ch == ']' || ch == '}' {
                depth -= 1;
            }
        }
        if depth <= 0 || idx >= lines.len() {
            return (text, idx);
        }
        text.push('\n');
        text.push_str(strip_toml_comment(lines[idx]).trim());
        idx += 1;
    }
}

pub(crate) fn array_string_items(collection: &str) -> Vec<String> {
    let trimmed = collection.trim();
    let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) else {
        return Vec::new();
    };
    let mut parts: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut in_str = false;
    let mut quote = ' ';
    for (idx, ch) in inner.char_indices() {
        if in_str {
            if ch == quote {
                in_str = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_str = true;
            quote = ch;
        } else if ch == ',' {
            parts.push(&inner[start..idx]);
            start = idx + 1;
        }
    }
    parts.push(&inner[start..]);
    parts
        .iter()
        .map(|part| unquote_value(part))
        .filter(|item| !item.is_empty())
        .collect()
}

pub(crate) fn table_field(body: &str, field: &str) -> Option<String> {
    let mut fields: Vec<&str> = Vec::new();
    let mut start = 0usize;
    let mut in_str = false;
    let mut quote = ' ';
    for (idx, ch) in body.char_indices() {
        if in_str {
            if ch == quote {
                in_str = false;
            }
        } else if ch == '"' || ch == '\'' {
            in_str = true;
            quote = ch;
        } else if ch == ',' || ch == '\n' {
            fields.push(&body[start..idx]);
            start = idx + 1;
        }
    }
    fields.push(&body[start..]);
    fields
        .iter()
        .filter_map(|field_text| field_text.trim().split_once('='))
        .find(|(key, _)| unquote_toml_key(key) == field)
        .map(|(_, value)| unquote_value(value))
}
