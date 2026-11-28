//! Reporting filename-template gate: the pure string grammar that
//! `--output` filename templates must satisfy (`{command}`, `{scope}`,
//! `{trace_id}`, `{phase}`, `{timestamp}`, `{ext}`). A reporting concern
//! owned by the containment core as a minimal pure string check (WO A1
//! task 4): no I/O, no clock, nothing but the template text itself. The
//! flow layer's `check_out_of_scope_output` applies it before any
//! out-of-scope output write is accepted.

const ALLOWED_TEMPLATE_VARS: [&str; 6] =
    ["command", "scope", "trace_id", "phase", "timestamp", "ext"];

pub fn validate_filename_template(template: &str) -> Result<(), String> {
    let allowed = ALLOWED_TEMPLATE_VARS.join(", ");
    let mut inside_variable = false;
    let mut variable = String::new();
    for character in template.chars() {
        match character {
            '{' => {
                if inside_variable {
                    return Err(format!(
                        "invalid filename_template `{template}`: nested `{{` in `{{{variable}}}`"
                    ));
                }
                inside_variable = true;
                variable.clear();
            }
            '}' => {
                if !inside_variable {
                    return Err(format!(
                        "invalid filename_template `{template}`: unmatched `}}`"
                    ));
                }
                inside_variable = false;
                if variable.is_empty() {
                    return Err(format!(
                        "invalid filename_template `{template}`: empty variable `{{}}`"
                    ));
                }
                if !ALLOWED_TEMPLATE_VARS.contains(&variable.as_str()) {
                    return Err(format!(
                        "unknown filename_template variable `{{{variable}}}` (allowed: {allowed})"
                    ));
                }
                variable.clear();
            }
            character if inside_variable => variable.push(character),
            _ => {}
        }
    }
    if inside_variable {
        return Err(format!("invalid filename_template `{template}`: unterminated `{{`"));
    }
    Ok(())
}

