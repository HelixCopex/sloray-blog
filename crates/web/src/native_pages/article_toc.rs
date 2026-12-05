//! Heading order, skipped levels and numbering mirror Astro's chapter tree.
use std::fmt::Write;

use super::public_shell::encode_component;
use crate::{article_artifact::TocHeading, html::escape};

struct Branch<'a> {
    heading: &'a TocHeading,
    number: String,
    children: Vec<usize>,
}

pub(super) fn branches(headings: &[TocHeading]) -> String {
    let Some(base) = headings.iter().map(|heading| heading.depth).min() else {
        return String::new();
    };
    let mut counters = [0_u32; 5];
    let mut tree: Vec<Branch<'_>> = Vec::with_capacity(headings.len());
    let mut roots = Vec::new();
    let mut ancestors: Vec<usize> = Vec::new();
    for heading in headings {
        let number = if heading.depth < 2 {
            String::new()
        } else {
            let level = heading.depth.min(6) as usize - 2;
            counters[level] += 1;
            counters[level + 1..].fill(0);
            counters[..=level]
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(".")
        };
        while ancestors
            .last()
            .is_some_and(|&index| tree[index].heading.depth >= heading.depth)
        {
            ancestors.pop();
        }
        let index = tree.len();
        tree.push(Branch {
            heading,
            number,
            children: Vec::new(),
        });
        if let Some(parent) = ancestors.last() {
            tree[*parent].children.push(index);
        } else {
            roots.push(index);
        }
        ancestors.push(index);
    }
    // An explicit work stack keeps deeply nested, corrupt artifacts from
    // creating a recursion path in the HTTP process.
    enum Work {
        Item(usize),
        CloseList,
    }
    let mut work: Vec<_> = roots.into_iter().rev().map(Work::Item).collect();
    let mut output = String::new();
    while let Some(item) = work.pop() {
        match item {
            Work::CloseList => output.push_str("</ol></li>"),
            Work::Item(index) => {
                let branch = &tree[index];
                let heading = branch.heading;
                let depth = i64::from(heading.depth) - i64::from(base);
                let href = escape(&encode_component(&heading.slug));
                let slug = escape(&heading.slug);
                let text = escape(&heading.text);
                let number = &branch.number;
                let _ = write!(
                    output,
                    r##"<li style="--toc-depth:{depth}"><a href="#{href}" data-heading-id="{slug}"><span class="toc-label">{text}</span><span class="toc-number" aria-hidden="true">{number}</span></a>"##
                );
                if branch.children.is_empty() {
                    output.push_str("</li>");
                } else {
                    output.push_str(r#"<ol class="toc-children">"#);
                    work.push(Work::CloseList);
                    work.extend(branch.children.iter().rev().copied().map(Work::Item));
                }
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_missing_level_numbers_and_escapes_anchors() {
        let heading = |depth, text: &str| TocHeading {
            depth,
            slug: text.into(),
            text: text.into(),
        };
        let html = branches(&[heading(2, "章"), heading(4, "<节>"), heading(2, "下一章")]);
        assert!(html.contains(r##"href="#%3C%E8%8A%82%3E" data-heading-id="&lt;节&gt;""##));
        assert!(html.contains(r#"aria-hidden="true">1.0.1</span>"#));
        assert!(html.contains(r#"</ol></li><li style="--toc-depth:0">"#));
        assert!(branches(&[]).is_empty());
    }
}
