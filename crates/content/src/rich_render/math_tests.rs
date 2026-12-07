//! Focused tests for `remark-math` delimiter semantics.

use super::math_scan;
use super::tree::Span;

fn tex(source: &str) -> Vec<(String, bool, bool)> {
    math_scan::container(
        source,
        Span {
            start: 0,
            end: source.len(),
        },
    )
    .into_iter()
    .map(|region| (region.tex, region.display, region.flow))
    .collect()
}

#[test]
fn padded_inline_formula_keeps_inner_spaces() {
    assert_eq!(tex("$ x + y $"), vec![("x + y".into(), false, false)]);
    assert_eq!(tex("$x $"), vec![("x ".into(), false, false)]);
    assert_eq!(tex("$ x$"), vec![(" x".into(), false, false)]);
    assert_eq!(tex("$  x  $"), vec![(" x ".into(), false, false)]);
}

#[test]
fn escaped_dollar_is_not_a_delimiter() {
    assert!(tex("\\$x\\$").is_empty());
    // Inside a formula the backslash is data, so the escaped `$` closes it.
    assert_eq!(tex("4 $\n5 \\$x\\$"), vec![("\n5 \\".into(), false, false)]);
}

#[test]
fn unmatched_dollar_stays_literal() {
    assert!(tex("15 unclosed: $x").is_empty());
    assert!(tex("$$$a$").is_empty());
    assert_eq!(tex("$a$b$"), vec![("a".into(), false, false)]);
    assert_eq!(tex("$a$$b$"), vec![("a$$b".into(), false, false)]);
}

#[test]
fn double_dollar_is_display_and_spans_lines() {
    assert_eq!(tex("$$x+y$$"), vec![("x+y".into(), true, false)]);
    assert_eq!(tex("$a\nb$"), vec![("a\nb".into(), false, false)]);
}

#[test]
fn backtick_pair_is_stripped_but_code_spans_are_not_formulas() {
    assert_eq!(tex("$`x`$"), vec![("x".into(), false, false)]);
    assert!(tex("`$x$`").is_empty());
}

#[test]
fn fence_runs_to_end_of_input_when_unterminated() {
    assert_eq!(
        tex("$$\n\\bar h=1\n"),
        vec![("\\bar h=1".into(), true, true)]
    );
    assert_eq!(tex("$$\na+b\n$$"), vec![("a+b".into(), true, true)]);
    assert_eq!(tex("   $$\n   a\n   $$"), vec![("a".into(), true, true)]);
}

#[test]
fn fence_meta_and_longer_closing_run() {
    assert_eq!(tex("$$asciimath\na\n$$$$"), vec![("a".into(), true, true)]);
}
