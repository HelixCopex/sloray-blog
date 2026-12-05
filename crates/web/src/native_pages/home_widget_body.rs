//! Request-time bodies for the synchronous home widgets.
//!
//! These are the no-JS-visible parts of the existing Astro islands: the
//! countdown list, the tag network with its topic tags, and the note. They keep
//! the same DOM and status attributes so the native page stays identical to the
//! static build. The surrounding card, loading/error shell and the guestbook
//! composer are rendered elsewhere.
use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use sloray_content::{
    tag_network::{TagNetwork, TagNode},
    theme_dto::CountdownItem,
};
use uuid::Uuid;

use super::public_shell::encode_component;
use crate::html::escape;

/// Disclosure marker shared with `ui/Icon.astro`.
const ICON_EXPAND: &str = r##"<svg class="icon" data-icon="expand" viewBox="0 0 24 24" aria-hidden="true" focusable="false"><use href="#mi-expand"></use></svg>"##;

const WEEKDAYS: [&str; 7] = ["周日", "周一", "周二", "周三", "周四", "周五", "周六"];

/// Body shown when the tag network read failed but the widget still renders.
pub(super) const TAG_NETWORK_UNAVAILABLE: &str =
    r#"<p role="alert">暂时无法读取，点击刷新重试。<a href="/tags">浏览标签目录</a></p>"#;

/// `<p class="widget-note">`; the note widget renders nothing for empty text.
pub(super) fn note(text: &str) -> String {
    if text.is_empty() {
        String::new()
    } else {
        format!(r#"<p class="widget-note">{}</p>"#, escape(text))
    }
}

struct ParsedDate {
    iso: String,
    formatted: String,
    weekday: &'static str,
    day_number: i64,
}

/// Parse `YYYY-MM-DD` exactly like `countdown.mjs`, including its rejection of
/// impossible dates and the JS `Date.UTC` two-digit-year quirk.
fn parse_date(value: &str) -> Option<ParsedDate> {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if bytes
        .iter()
        .enumerate()
        .any(|(index, byte)| index != 4 && index != 7 && !byte.is_ascii_digit())
    {
        return None;
    }
    let year: i32 = value[0..4].parse().ok()?;
    let month: u32 = value[5..7].parse().ok()?;
    let day: u32 = value[8..10].parse().ok()?;
    if year < 100 {
        return None;
    }
    let date = NaiveDate::from_ymd_opt(year, month, day)?;
    Some(ParsedDate {
        iso: value.to_owned(),
        formatted: value.replace('-', "/"),
        weekday: WEEKDAYS[date.weekday().num_days_from_sunday() as usize],
        day_number: day_number(date),
    })
}

fn day_number(date: NaiveDate) -> i64 {
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).expect("fixed epoch");
    date.signed_duration_since(epoch).num_days()
}

/// The Asia/Shanghai calendar day; China has no DST, so UTC+8 is exact.
fn shanghai_today(now: DateTime<Utc>) -> NaiveDate {
    (now + Duration::hours(8)).date_naive()
}

fn default_new_year(today: NaiveDate) -> CountdownItem {
    let target = if today.month() == 1 && today.day() == 1 {
        today.year()
    } else {
        today.year() + 1
    };
    CountdownItem {
        title: format!("{target} 年新年"),
        date: format!("{target}-01-01"),
    }
}

struct Entry {
    title: String,
    date: String,
    formatted: String,
    weekday: &'static str,
    status: &'static str,
    days: i64,
    label: &'static str,
    accessible: String,
}

fn countdown_entries(items: &[CountdownItem], now: DateTime<Utc>) -> Vec<Entry> {
    let today = shanghai_today(now);
    let today_number = day_number(today);
    let mut source: Vec<(String, ParsedDate)> = items
        .iter()
        .filter_map(|item| {
            let title = item.title.trim();
            if title.is_empty() {
                return None;
            }
            parse_date(&item.date).map(|parsed| (title.to_owned(), parsed))
        })
        .collect();
    if source.is_empty() {
        let fallback = default_new_year(today);
        let parsed = parse_date(&fallback.date).expect("new year date is valid");
        source.push((fallback.title, parsed));
    }
    source
        .into_iter()
        .map(|(title, parsed)| {
            let diff = parsed.day_number - today_number;
            let status = match diff {
                days if days > 0 => "upcoming",
                0 => "today",
                _ => "past",
            };
            let days = diff.abs();
            let label = match status {
                "upcoming" => "还有",
                "today" => "就是今天",
                _ => "已过",
            };
            let accessible = if status == "today" {
                format!("{title}，{} {}，就是今天", parsed.formatted, parsed.weekday)
            } else {
                format!(
                    "{title}，{} {}，{label} {days} 天",
                    parsed.formatted, parsed.weekday
                )
            };
            Entry {
                title,
                date: parsed.iso,
                formatted: parsed.formatted,
                weekday: parsed.weekday,
                status,
                days,
                label,
                accessible,
            }
        })
        .collect()
}

fn render_entry(entry: &Entry) -> String {
    let mut out = String::new();
    let _ = write!(
        out,
        r#"<li class="countdown-item" data-state="{}"><div class="countdown-meta"><strong class="countdown-title">{}</strong><span class="countdown-date"><time datetime="{}">{}</time><span>{}</span></span></div><div class="countdown-badge" aria-label="{}">"#,
        escape(entry.status),
        escape(&entry.title),
        escape(&entry.date),
        escape(&entry.formatted),
        escape(entry.weekday),
        escape(&entry.accessible),
    );
    if entry.status == "today" {
        out.push_str(r#"<span class="countdown-today">就是今天</span>"#);
    } else {
        let _ = write!(
            out,
            r#"<span class="countdown-prefix">{}</span><span class="countdown-days">{}</span><span class="countdown-unit">天</span>"#,
            escape(entry.label),
            entry.days,
        );
    }
    out.push_str("</div></li>");
    out
}

/// `<div class="countdown-widget">` body for the countdown widget.
pub(super) fn countdown(items: &[CountdownItem], now: DateTime<Utc>) -> String {
    let mut out =
        String::from(r#"<div class="countdown-widget"><ul class="countdown-list" role="list">"#);
    for entry in countdown_entries(items, now) {
        out.push_str(&render_entry(&entry));
    }
    out.push_str("</ul></div>");
    out
}

struct Topic<'a> {
    title: String,
    key: String,
    tags: Vec<&'a TagNode>,
}

/// Order two ids the way `Array.prototype.sort()` orders their string forms.
fn ordered_pair(first: Uuid, second: Uuid) -> (String, String) {
    let first = first.to_string();
    let second = second.to_string();
    if first <= second {
        (first, second)
    } else {
        (second, first)
    }
}

fn render_topic_tags<'a>(tags: impl IntoIterator<Item = &'a TagNode>) -> String {
    let mut out = String::from(r#"<ul class="topic-tags" role="list">"#);
    for tag in tags {
        let href = escape(&encode_component(&tag.slug));
        let _ = write!(
            out,
            r#"<li><a href="/tags/{href}">{}</a></li>"#,
            escape(&tag.name)
        );
    }
    out.push_str("</ul>");
    out
}

/// `<ul class="topic-tags">` for a flat list of tags.
fn topic_tags(tags: &[TagNode]) -> String {
    render_topic_tags(tags)
}

/// `<div class="tag-network">` body for the tag network widget.
pub(super) fn tag_network(network: &TagNetwork) -> String {
    let by_id: HashMap<Uuid, &TagNode> = network.nodes.iter().map(|node| (node.id, node)).collect();
    let mut topics: Vec<Topic<'_>> = Vec::new();
    for group in &network.groups {
        let tags: Vec<&TagNode> = group
            .tag_ids
            .iter()
            .filter_map(|id| by_id.get(id).copied())
            .collect();
        if tags.len() < 2 {
            continue;
        }
        let (first, second) = (tags[0], tags[1]);
        let (low, high) = ordered_pair(first.id, second.id);
        topics.push(Topic {
            title: format!("{}与{}", first.name, second.name),
            key: format!("{low}/{high}"),
            tags,
        });
    }
    let grouped: HashSet<Uuid> = topics
        .iter()
        .flat_map(|topic| topic.tags.iter().map(|tag| tag.id))
        .collect();
    let ungrouped: Vec<&TagNode> = network
        .nodes
        .iter()
        .filter(|node| !grouped.contains(&node.id))
        .collect();
    if !topics.is_empty() && !ungrouped.is_empty() {
        topics.push(Topic {
            title: "其他标签".into(),
            key: "other".into(),
            tags: ungrouped,
        });
    }
    let mut out = String::from(r#"<div class="tag-network">"#);
    if topics.is_empty() {
        if network.nodes.is_empty() {
            out.push_str(r#"<p class="muted">还没有公开标签。</p>"#);
        } else {
            out.push_str(&topic_tags(&network.nodes));
        }
    } else {
        out.push_str(r#"<div class="tag-topics">"#);
        let count = topics.len();
        for (index, topic) in topics.iter().enumerate() {
            let title = escape(&topic.title);
            let open = if index == 0 && (count == 1 || topic.tags.len() <= 6) {
                " open"
            } else {
                ""
            };
            let _ = write!(
                out,
                r#"<details class="tag-topic" data-topic="{}"{open}><summary><span class="topic-name" title="{title}">{title}</span>"#,
                escape(&topic.key),
            );
            out.push_str(ICON_EXPAND);
            out.push_str("</summary><animated-disclosure>");
            out.push_str(&render_topic_tags(topic.tags.iter().copied()));
            out.push_str("</animated-disclosure></details>");
        }
        out.push_str("</div>");
    }
    if network.total_tags > 0 {
        let _ = write!(
            out,
            r#"<a class="network-directory" href="/tags"><span>全部 {} 个标签</span>"#,
            network.total_tags,
        );
        out.push_str(ICON_EXPAND);
        out.push_str("</a>");
    }
    out.push_str("</div>");
    out
}

#[cfg(test)]
mod tests {
    use sloray_content::tag_network::TagGroup;

    use super::*;

    fn at(value: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(value)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn node(id: u128, slug: &str, name: &str) -> TagNode {
        TagNode {
            id: Uuid::from_u128(id),
            slug: slug.into(),
            name: name.into(),
            post_count: 1,
        }
    }

    fn group(ids: &[Uuid]) -> TagGroup {
        TagGroup {
            tag_ids: ids.to_vec(),
        }
    }

    fn network(nodes: Vec<TagNode>, groups: Vec<TagGroup>, total_tags: i64) -> TagNetwork {
        TagNetwork {
            groups,
            nodes,
            edges: vec![],
            total_tags,
        }
    }

    #[test]
    fn note_escapes_and_hides_empty_text() {
        assert_eq!(note(""), "");
        assert_eq!(
            note("<b>x</b>"),
            r#"<p class="widget-note">&lt;b&gt;x&lt;/b&gt;</p>"#
        );
    }

    #[test]
    fn countdown_defaults_to_shanghai_next_new_year() {
        let upcoming = countdown(&[], at("2026-12-31T15:30:00Z"));
        assert!(upcoming.contains(r#"data-state="upcoming""#));
        assert!(upcoming.contains("2027 年新年"));
        assert!(upcoming.contains(r#"<time datetime="2027-01-01">2027/01/01</time>"#));
        assert!(upcoming.contains(r#"aria-label="2027 年新年，2027/01/01 周五，还有 1 天""#));
        let today = countdown(&[], at("2026-12-31T16:30:00Z"));
        assert!(today.contains(r#"data-state="today""#));
        assert!(today.contains(r#"<span class="countdown-today">就是今天</span>"#));
    }

    #[test]
    fn countdown_keeps_order_and_drops_invalid_dates() {
        let items = vec![
            CountdownItem {
                title: " 发布日 ".into(),
                date: "2027-01-10".into(),
            },
            CountdownItem {
                title: "周年".into(),
                date: "2027-01-01".into(),
            },
            CountdownItem {
                title: "回望".into(),
                date: "2026-12-25".into(),
            },
            CountdownItem {
                title: "无效".into(),
                date: "2027-02-30".into(),
            },
            CountdownItem {
                title: "  ".into(),
                date: "2027-01-02".into(),
            },
        ];
        let html = countdown(&items, at("2026-12-31T16:30:00Z"));
        assert_eq!(html.matches(r#"class="countdown-item""#).count(), 3);
        assert!(html.contains(r#"<span class="countdown-days">9</span>"#));
        assert!(html.contains(r#"data-state="past""#));
        assert!(!html.contains("无效"));
    }

    #[test]
    fn countdown_escapes_event_titles() {
        let items = [CountdownItem {
            title: "<img src=x onerror=alert(1)>&'\"".into(),
            date: "2027-01-01".into(),
        }];
        let html = countdown(&items, at("2026-12-31T16:30:00Z"));
        assert!(!html.contains("<img"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;&amp;&#39;&quot;"));
    }

    #[test]
    fn tag_network_groups_topics_and_adds_other() {
        let nodes = vec![
            node(0x10, "book", "书评"),
            node(0x20, "read", "阅读"),
            node(0x30, "travel", "旅行"),
            node(0x40, "photo", "摄影"),
            node(0x50, "orphan", "孤立"),
        ];
        let ids: Vec<Uuid> = nodes.iter().map(|node| node.id).collect();
        let html = tag_network(&network(
            nodes,
            vec![group(&ids[0..2]), group(&ids[2..4])],
            5,
        ));
        assert!(html.contains(
            r#"<details class="tag-topic" data-topic="00000000-0000-0000-0000-000000000010/00000000-0000-0000-0000-000000000020" open>"#
        ));
        assert!(html.contains("书评与阅读") && html.contains("旅行与摄影"));
        assert!(html.contains(r#"title="其他标签">其他标签</span>"#));
        assert!(html.contains(r#"<a href="/tags/orphan">孤立</a>"#));
        assert!(html.contains(r#"<span>全部 5 个标签</span>"#));
    }

    #[test]
    fn tag_network_key_sorts_ids_but_keeps_title_order() {
        let (first, second) = (node(0x20, "b", "乙"), node(0x10, "a", "甲"));
        let ids = [first.id, second.id];
        let html = tag_network(&network(vec![first, second], vec![group(&ids)], 2));
        assert!(html.contains("乙与甲"));
        assert!(html.contains(
            r#"data-topic="00000000-0000-0000-0000-000000000010/00000000-0000-0000-0000-000000000020""#
        ));
    }

    #[test]
    fn tag_network_matches_the_exact_astro_structure() {
        let (first, second) = (node(0x10, "a", "甲"), node(0x20, "b", "乙"));
        let ids = [first.id, second.id];
        let html = tag_network(&network(vec![first, second], vec![group(&ids)], 2));
        let expected = format!(
            r#"<div class="tag-network"><div class="tag-topics"><details class="tag-topic" data-topic="00000000-0000-0000-0000-000000000010/00000000-0000-0000-0000-000000000020" open><summary><span class="topic-name" title="甲与乙">甲与乙</span>{icon}</summary><animated-disclosure><ul class="topic-tags" role="list"><li><a href="/tags/a">甲</a></li><li><a href="/tags/b">乙</a></li></ul></animated-disclosure></details></div><a class="network-directory" href="/tags"><span>全部 2 个标签</span>{icon}</a></div>"#,
            icon = ICON_EXPAND,
        );
        assert_eq!(html, expected);
    }

    #[test]
    fn tag_network_opens_only_a_short_or_single_topic() {
        let make = |count: u128| -> Vec<TagNode> {
            (1..=count).map(|i| node(i * 0x10, "s", "名")).collect()
        };
        let pairs_nodes = make(9);
        let ids: Vec<Uuid> = pairs_nodes.iter().map(|node| node.id).collect();
        let pairs = network(pairs_nodes, vec![group(&ids[..7]), group(&ids[7..])], 9);
        assert!(!tag_network(&pairs).contains(" open>"));
        let single_nodes = make(7);
        let ids: Vec<Uuid> = single_nodes.iter().map(|node| node.id).collect();
        let single = network(single_nodes, vec![group(&ids)], 7);
        assert!(tag_network(&single).contains(" open>"));
    }

    #[test]
    fn tag_network_renders_empty_and_flat_lists() {
        let empty = network(vec![], vec![], 0);
        let html = tag_network(&empty);
        assert!(html.contains(r#"<p class="muted">还没有公开标签。</p>"#));
        assert!(!html.contains("network-directory"));
        let flat = network(vec![node(1, "a b", "书 <评>")], vec![], 1);
        assert!(tag_network(&flat).contains(
            r#"<ul class="topic-tags" role="list"><li><a href="/tags/a%20b">书 &lt;评&gt;</a></li></ul>"#
        ));
    }

    #[test]
    fn tag_network_unavailable_matches_the_astro_alert() {
        assert!(TAG_NETWORK_UNAVAILABLE.contains(r#"<a href="/tags">浏览标签目录</a>"#));
    }
}
