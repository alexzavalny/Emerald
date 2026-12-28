use crate::vault::{self, Index, title};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize, PartialEq, Default)]
#[serde(deny_unknown_fields)]
pub struct View {
    pub columns: Vec<String>,
    pub folder: String,
    pub filter: String,
    pub contains: String,
    /// Further (key, text) filters. Absent from files that have a single filter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<(String, String)>,
    pub sort: String,
    pub descending: bool,
}

pub fn value<'a>(path: &'a str, e: &'a vault::Entry, key: &str) -> &'a str {
    if key.is_empty() {
        title(path)
    } else {
        e.properties.fields.get(key).map_or("", String::as_str)
    }
}

/// Filter key for every property. `valid_key` rejects it, so no real property can collide.
pub const ANY: &str = "*";

pub fn keys(index: &Index) -> BTreeSet<String> {
    index
        .notes
        .values()
        .flat_map(|e| e.properties.fields.keys().cloned())
        .collect()
}

fn matches(path: &str, e: &vault::Entry, key: &str, q: &str) -> bool {
    let has = |s: &str| s.to_lowercase().contains(q);
    if key == ANY {
        e.properties.fields.iter().any(|(k, v)| has(k) || has(v))
    } else {
        has(value(path, e, key))
    }
}

impl View {
    pub fn filters(&self) -> impl Iterator<Item = (&str, &str)> {
        std::iter::once((&self.filter, &self.contains))
            .chain(self.more.iter().map(|(k, q)| (k, q)))
            .map(|(k, q)| (k.as_str(), q.as_str()))
            .filter(|(_, q)| !q.is_empty())
    }
    pub fn rows<'a>(&self, index: &'a Index) -> Vec<&'a String> {
        let filters: Vec<_> = self.filters().map(|(k, q)| (k, q.to_lowercase())).collect();
        let prefix = format!("{}/", self.folder);
        let mut rows: Vec<_> = index
            .notes
            .iter()
            .filter(|(p, e)| {
                (self.folder.is_empty() || p.starts_with(&prefix))
                    && filters.iter().all(|(k, q)| matches(p, e, k, q))
            })
            .map(|(p, _)| p)
            .collect();
        let get = |p: &'a String| value(p, &index.notes[p], &self.sort);
        let numeric = !self.sort.is_empty()
            && rows
                .iter()
                .map(|p| get(p))
                .filter(|s| !s.is_empty())
                .all(|s| s.parse::<f64>().is_ok());
        rows.sort_by(|a, b| {
            let (a, b) = (get(a), get(b));
            if a.is_empty() || b.is_empty() {
                return a.is_empty().cmp(&b.is_empty());
            }
            let order = if numeric {
                a.parse::<f64>()
                    .unwrap()
                    .total_cmp(&b.parse::<f64>().unwrap())
            } else {
                a.to_lowercase().cmp(&b.to_lowercase())
            };
            if self.descending {
                order.reverse()
            } else {
                order
            }
        });
        rows
    }
    pub fn toggle(&mut self, key: &str) {
        self.descending = self.sort == key && !self.descending;
        self.sort = key.into();
    }
}
