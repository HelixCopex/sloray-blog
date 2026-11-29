use serde_json::Value;

#[test]
#[ignore = "Run scripts/check-comment-scoring.mjs with the pinned FCaptcha checkout"]
fn checkbox_reference() {
    let fixture = std::fs::read(std::env::var("SLORAY_CAPTCHA_CORPUS").unwrap()).unwrap();
    let rows: Vec<Value> = serde_json::from_slice(&fixture).unwrap();
    let mut human = 0;
    let mut rejected = 0;
    let mut differences = Vec::new();
    for row in &rows {
        let signals = &row["signals"];
        let timing = signals
            .pointer("/temporal/pow")
            .and_then(|p| serde_json::from_value(p.clone()).ok());
        let score = super::score(signals, row["ua"].as_str().unwrap(), timing.as_ref());
        if (score - row["score"].as_f64().unwrap()).abs() > 1e-8 {
            differences.push((row["id"].clone(), score, row["score"].clone()));
        }
        if row["label"] == "human" {
            human += 1;
            if score >= 0.5 {
                rejected += 1;
            }
        }
    }
    println!(
        "{} widget captures, {} labelled human, {} human rejections, {} differing scores",
        rows.len(),
        human,
        rejected,
        differences.len()
    );
    assert!(
        differences.is_empty(),
        "{:?}",
        differences.iter().take(8).collect::<Vec<_>>()
    );
    assert_eq!(rejected, 0);
}
