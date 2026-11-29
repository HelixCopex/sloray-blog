use crate::Mode;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Capture {
    Form,
    Invisible,
    Checkbox,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Label {
    Human,
    Agent,
}

#[derive(Deserialize)]
struct Sample {
    id: String,
    capture: Capture,
    label: Label,
    signals: Value,
    ua: String,
    score: f64,
}

#[derive(Default)]
struct Outcomes {
    total: usize,
    old_rejected: usize,
    step_up: usize,
    hard_rejected: usize,
}

impl Outcomes {
    fn record(&mut self, old_rejected: bool, step_up: bool, hard_rejected: bool) {
        self.total += 1;
        self.old_rejected += usize::from(old_rejected);
        self.step_up += usize::from(step_up);
        self.hard_rejected += usize::from(hard_rejected);
    }

    fn report(&self, panel: &str, label: &str) {
        let rate = |count| {
            format!(
                "{count}/{} ({:.1}%)",
                self.total,
                100.0 * count as f64 / self.total as f64
            )
        };
        println!(
            "{panel} {label}: old hard reject {}, new withheld {} (step-up {}, hard reject {})",
            rate(self.old_rejected),
            rate(self.step_up + self.hard_rejected),
            rate(self.step_up),
            rate(self.hard_rejected)
        );
    }
}

#[derive(Default)]
struct Panel {
    humans: Outcomes,
    agents: Outcomes,
}

impl Panel {
    fn record(&mut self, label: &Label, old_rejected: bool, step_up: bool, hard_rejected: bool) {
        match label {
            Label::Human => &mut self.humans,
            Label::Agent => &mut self.agents,
        }
        .record(old_rejected, step_up, hard_rejected);
    }

    fn check(&self, name: &str, humans: usize, agents: usize, minimum_agent_step_ups: usize) {
        assert_eq!((self.humans.total, self.agents.total), (humans, agents));
        self.humans.report(name, "labelled human");
        self.agents.report(name, "labelled agent");
        assert_eq!(self.humans.old_rejected, 0, "{name} reference rejection");
        assert_eq!(self.humans.hard_rejected, 0, "{name} human rejection");
        assert_eq!(self.humans.step_up, 0, "{name} human step-up");
        assert!(
            self.agents.step_up >= minimum_agent_step_ups,
            "{name} agent step-ups fell below {minimum_agent_step_ups}"
        );
    }
}

#[test]
#[ignore = "Run scripts/check-comment-scoring.mjs with the pinned FCaptcha checkout"]
fn capture_reference() {
    let fixture = std::fs::read(std::env::var("SLORAY_CAPTCHA_CORPUS").unwrap()).unwrap();
    let rows: Vec<Sample> = serde_json::from_slice(&fixture).unwrap();
    let mut checkbox = Panel::default();
    let mut invisible = Panel::default();
    let mut forms = Panel::default();
    let mut standalone = Panel::default();
    let mut results = Vec::new();
    for row in rows {
        let mode = match row.capture {
            Capture::Checkbox => Mode::Checkbox,
            Capture::Form | Capture::Invisible => Mode::Invisible,
        };
        let timing = row
            .signals
            .pointer("/temporal/pow")
            .and_then(|p| serde_json::from_value(p.clone()).ok());
        let score = super::score(&row.signals, &row.ua, timing.as_ref(), mode);
        assert!(
            (score - row.score).abs() <= 1e-8,
            "upstream score mismatch for {}",
            row.id
        );
        let old_rejected = score >= 0.5;
        let decision = super::assessment(&row.signals, &row.ua, timing.as_ref(), mode);
        let step_up = decision.requires_step_up();
        let hard_rejected = decision.rejects();
        let result = if hard_rejected {
            "rejected"
        } else if step_up {
            "step_up"
        } else {
            "issued"
        };
        results.push(serde_json::json!({ "id": row.id, "score": score, "result": result }));
        assert!(
            !(step_up && hard_rejected),
            "overlapping outcomes for {}",
            row.id
        );
        assert_eq!(
            hard_rejected, old_rejected,
            "changed hard rejection for {}",
            row.id
        );
        match row.capture {
            Capture::Checkbox => {
                assert!(
                    !step_up,
                    "checkbox requested another step-up for {}",
                    row.id
                );
                checkbox.record(&row.label, old_rejected, step_up, hard_rejected);
            }
            Capture::Form | Capture::Invisible => {
                invisible.record(&row.label, old_rejected, step_up, hard_rejected);
                let panel = match row.capture {
                    Capture::Form => &mut forms,
                    _ => &mut standalone,
                };
                panel.record(&row.label, old_rejected, step_up, hard_rejected);
            }
        }
    }
    invisible.check("invisible (all)", 26, 21, 11);
    standalone.check("invisible (standalone)", 6, 6, 1);
    forms.check("invisible (form)", 20, 15, 10);
    checkbox.check("checkbox", 24, 24, 0);
    assert_eq!(invisible.agents.old_rejected, 0);
    assert_eq!(checkbox.agents.old_rejected, 9);
    if let Some(path) = std::env::var_os("SLORAY_CAPTCHA_RESULTS") {
        std::fs::write(path, serde_json::to_vec_pretty(&results).unwrap()).unwrap();
    }
}
