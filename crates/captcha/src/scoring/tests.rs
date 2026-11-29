use serde_json::Value;

#[test]
#[ignore = "Run scripts/check-comment-scoring.mjs with the pinned FCaptcha checkout"]
fn capture_reference() {
    let fixture = std::fs::read(std::env::var("SLORAY_CAPTCHA_CORPUS").unwrap()).unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&fixture).unwrap();
    let mut totals = [[0; 4]; 2];
    let mut differences = Vec::new();
    for row in &rows {
        let signals = &row["signals"];
        let timing = signals
            .pointer("/temporal/pow")
            .and_then(|p| serde_json::from_value(p.clone()).ok());
        let widget = row["widget"] == true;
        let mode = if widget {
            crate::Mode::Checkbox
        } else {
            crate::Mode::Invisible
        };
        let score = super::score(signals, row["ua"].as_str().unwrap(), timing.as_ref(), mode);
        if (score - row["score"].as_f64().unwrap()).abs() > 1e-8 {
            differences.push((row["id"].clone(), score, row["score"].clone()));
        }
        let counts = &mut totals[usize::from(widget)];
        let i = if row["label"] == "human" { 0 } else { 2 };
        counts[i] += 1;
        counts[i + 1] += usize::from(score >= 0.5);
    }
    for (mode, [people, rejected, agents, blocked]) in ["invisible", "checkbox"].iter().zip(totals)
    {
        println!(
            "{mode}: {rejected}/{people} labelled humans rejected, {blocked}/{agents} labelled agents blocked"
        );
    }
    assert!(
        differences.is_empty(),
        "{:?}",
        differences.iter().take(8).collect::<Vec<_>>()
    );
    for counts in totals {
        assert!(counts[0] > 0 && counts[2] > 0);
        assert_eq!(counts[1], 0);
    }
}
