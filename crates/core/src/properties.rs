use serde_yaml::Value;
use std::collections::BTreeMap;

#[derive(Default, Clone)]
pub struct Properties {
    raw: String,
    pub fields: BTreeMap<String, String>,
    pub locked: bool,
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.contains(['\n', '\r']) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        Value::Null => Some(String::new()),
        Value::Sequence(v) if v.iter().all(|i| i.is_string()) => serde_json::to_string(v).ok(),
        _ => None,
    }
}

/// Starts the body of an encrypted note. The body decides, so a note stays locked even when
/// `encrypted` is lost.
pub const SECRET: &str = "emerald-secret:1:";

/// The encrypted text of a secret note, in base64.
pub fn secret_payload(text: &str) -> Option<&str> {
    Properties::split(text).1.trim().strip_prefix(SECRET)
}

pub fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || " _-".contains(c))
        && matches!(serde_yaml::from_str::<Value>(key),Ok(Value::String(s)) if s==key)
}

impl Properties {
    pub fn split(text: &str) -> (Self, &str) {
        let Some(rest) = text
            .strip_prefix("---\n")
            .or_else(|| text.strip_prefix("---\r\n"))
        else {
            return (Self::default(), text);
        };
        let mut len = 0;
        for line in rest.split_inclusive('\n') {
            if line.trim_end() == "---" {
                let contents = &rest[..len];
                if !contents.trim().is_empty()
                    && !contents
                        .lines()
                        .any(|l| l.contains(':') || l.trim_start().starts_with('#'))
                {
                    break;
                }
                let end = text.len() - rest.len() + len + line.len();
                let mut p = Self {
                    raw: text[..end].into(),
                    ..Default::default()
                };
                // Only patch unambiguous single-line fields. Never serialize the entire YAML document.
                for row in contents
                    .lines()
                    .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
                {
                    let Some((key, _)) = row.split_once(':') else {
                        p.locked = true;
                        continue;
                    };
                    if !valid_key(key) || p.fields.contains_key(key) {
                        p.locked = true;
                        continue;
                    }
                    let value = serde_yaml::from_str::<Value>(row)
                        .ok()
                        .and_then(|v| scalar(v.get(key)?));
                    if let Some(value) = value {
                        p.fields.insert(key.into(), value);
                    } else {
                        p.locked = true;
                    }
                }
                if !contents.trim().is_empty()
                    && !matches!(
                        serde_yaml::from_str::<Value>(contents),
                        Ok(Value::Mapping(_) | Value::Null)
                    )
                {
                    p.locked = true;
                }
                return (p, &text[end..]);
            }
            len += line.len();
        }
        (Self::default(), text)
    }
    /// The picture above the title. Any other use of the name stays an ordinary property.
    pub fn cover(&self) -> Option<&str> {
        self.fields
            .get("cover")
            .map(String::as_str)
            .filter(|path| crate::vault::is_image(path) && !path.contains(':'))
    }
    pub fn lines(&self) -> usize {
        self.raw.lines().count()
    }
    pub fn join(&self, body: &str, crlf: bool) -> String {
        let mut out = self.raw.clone();
        if !body.is_empty() && !out.is_empty() && !out.ends_with('\n') {
            out.push_str(if crlf { "\r\n" } else { "\n" });
        }
        out.push_str(body);
        out
    }
    pub fn set(&mut self, key: &str, value: Option<&str>, crlf: bool) {
        if self.locked || !valid_key(key) {
            return;
        }
        let nl = if crlf { "\r\n" } else { "\n" };
        let row = value.map(|s| {
            let encoded = if matches!(s, "true" | "false")
                || serde_json::from_str::<serde_json::Number>(s).is_ok()
                || serde_json::from_str::<Vec<String>>(s).is_ok()
            {
                s.to_string()
            } else {
                serde_json::to_string(s).unwrap()
            };
            format!("{key}: {encoded}{nl}")
        });
        let mut out = format!("---{nl}");
        let mut found = false;
        for line in self.raw.split_inclusive('\n').skip(1) {
            if line.trim_end() == "---" {
                break;
            }
            if line.split_once(':').is_some_and(|(k, _)| k == key) {
                found = true;
                if let Some(r) = &row {
                    out.push_str(r)
                }
            } else {
                out.push_str(line)
            }
        }
        if !found && let Some(r) = row {
            out.push_str(&r)
        }
        if out.len() == 3 + nl.len() {
            *self = Self::default();
            return;
        }
        out.push_str("---");
        out.push_str(nl);
        *self = Self::split(&out).0;
    }
}
