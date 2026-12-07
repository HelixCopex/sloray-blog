//! github-slugger-compatible heading ids and the table of contents.

use std::collections::BTreeMap;

use regex::Regex;
use std::sync::OnceLock;

use super::Render;
use super::tree::{Node, text_content};

#[derive(Default)]
pub struct Slugger {
    seen: BTreeMap<String, usize>,
}

impl Slugger {
    pub fn slug(&mut self, text: &str) -> String {
        let base = slug(text);
        let original = base.clone();
        let mut result = base;
        while self.seen.contains_key(&result) {
            let count = self
                .seen
                .get_mut(&original)
                .expect("original recorded with its first result");
            *count += 1;
            result = format!("{original}-{count}");
        }
        self.seen.insert(result.clone(), 0);
        result
    }
}

fn allowed_regex() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    // github-slugger keeps Unicode letters, marks, decimal digits, `_` and `-`;
    // everything else (including circled numbers) is removed. Spaces become `-`.
    REGEX.get_or_init(|| Regex::new(r"[\p{L}\p{M}\p{Nd}_-]").expect("regex"))
}

pub fn slug(value: &str) -> String {
    let lowered = value.to_lowercase();
    let mut output = String::with_capacity(lowered.len());
    for character in lowered.chars() {
        if character == ' ' {
            output.push('-');
        } else if allowed_regex().is_match(&character.to_string()) {
            output.push(character);
        }
    }
    output
}

/// Assign ids in document order and return the TOC.
pub fn assign(_state: &mut Render<'_>, nodes: &mut [Node]) -> Vec<super::Heading> {
    let mut slugger = Slugger::default();
    let mut headings = Vec::new();
    walk(nodes, &mut slugger, &mut headings);
    headings
}

fn walk(nodes: &mut [Node], slugger: &mut Slugger, headings: &mut Vec<super::Heading>) {
    for node in nodes.iter_mut() {
        let Some(tag) = node.tag().map(str::to_owned) else {
            continue;
        };
        if let Some(depth) = heading_depth(&tag) {
            let text = text_content(node);
            let slug = if node.attr("id").is_none() {
                let slug = slugger.slug(&text);
                node.set_attr("id", slug.clone());
                slug
            } else {
                node.attr("id").unwrap_or_default().to_owned()
            };
            headings.push(super::Heading { depth, slug, text });
        }
        if let Some(children) = node.children_mut() {
            walk(children, slugger, headings);
        }
    }
}

fn heading_depth(tag: &str) -> Option<u8> {
    let depth = tag.strip_prefix('h')?.parse::<u8>().ok()?;
    (1..=6).contains(&depth).then_some(depth)
}
