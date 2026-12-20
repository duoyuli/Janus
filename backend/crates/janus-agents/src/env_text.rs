//! An agent's environment as its editor shows it: one `KEY=value` line per variable
//! (`env_text`), and an auth's template brought into what the person typed (`with_template`).

use serde_json::Value;

/// One `KEY=value` line, the value quoted when it has a space or a `#`, or is quoted already.
fn env_line(k: &str, v: &str) -> String {
    let needs = v.chars().any(|c| c.is_whitespace() || c == '#');
    let quoted = v.chars().next().is_some_and(|q| (q == '"' || q == '\'') && v.ends_with(q));
    if needs || quoted { format!("{k}=\"{v}\"") } else { format!("{k}={v}") }
}

/// An agent's environment as the editor's text: one line per variable, by name, a private value
/// not shown (`null`) as its name alone, which keeps it when saved.
pub fn env_text(env: &Value) -> String {
    let mut vars: Vec<(&String, &Value)> = env.as_object().into_iter().flatten().collect();
    vars.sort_by(|a, b| a.0.cmp(b.0));
    vars.iter()
        .map(|(k, v)| match v {
            Value::Null => k.to_string(),
            v => env_line(k, v.as_str().unwrap_or("")),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The variable a line sets or keeps: `export KEY=value`, `KEY=value` or a bare `KEY`.
fn env_name(line: &str) -> Option<&str> {
    let l = line.trim();
    if l.is_empty() || l.starts_with('#') {
        return None;
    }
    let l = l.strip_prefix("export ").map(str::trim).unwrap_or(l);
    let name = l.split('=').next().unwrap_or("").trim();
    (!name.is_empty()).then_some(name)
}

/// The environment text with an auth's template brought in: its lines for variables the text does
/// not set yet go after what is there, so a value already typed or pasted is never replaced.
pub fn with_template(text: &str, template: &str) -> String {
    let have: std::collections::HashSet<&str> = text.lines().filter_map(env_name).collect();
    let add = template.lines().filter(|l| env_name(l).is_some_and(|n| !have.contains(n)));
    let kept = text.trim();
    (!kept.is_empty()).then_some(kept).into_iter().chain(add).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_environment_reads_as_lines_and_a_template_only_adds() {
        let env = json!({ "B": "two words", "A": "x", "TOKEN": null, "Q": "'quoted'", "H": "a#b" });
        assert_eq!(env_text(&env), "A=x\nB=\"two words\"\nH=\"a#b\"\nQ=\"'quoted'\"\nTOKEN");
        assert_eq!(env_text(&Value::Null), "");
        let template = "export A=template\nexport C=new\n# a comment\n";
        assert_eq!(with_template("A=mine\n", template), "A=mine\nexport C=new");
        assert_eq!(with_template("", template), "export A=template\nexport C=new");
        assert_eq!(with_template("export C\n", template), "export C\nexport A=template", "a bare name counts as set");
        let template = "export ANTHROPIC_BASE_URL=https://xxx.xxx.com\nexport ANTHROPIC_AUTH_TOKEN=sk-xxx\nexport ANTHROPIC_MODEL=m";
        assert_eq!(with_template("  \n", template), template);
        let typed = "# my gateway\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=mine\n";
        let once = with_template(typed, template);
        assert_eq!(
            once,
            "# my gateway\nANTHROPIC_AUTH_TOKEN\nexport ANTHROPIC_MODEL=mine\nexport ANTHROPIC_BASE_URL=https://xxx.xxx.com"
        );
        assert_eq!(with_template(&once, template), once, "twice adds nothing more");
        assert_eq!(env_name("KEY = value"), Some("KEY"));
    }
}
