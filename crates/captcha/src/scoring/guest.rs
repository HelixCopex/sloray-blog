//! Comment-specific admission decisions on top of the pinned FCaptcha browser score.
use crate::{Mode, Timing};
use serde_json::Value;

pub(crate) struct Assessment {
    pub(crate) score: f64,
    confirm_input: bool,
}

impl Assessment {
    pub(crate) fn rejects(&self) -> bool {
        self.score >= 0.5
    }

    pub(crate) fn requires_step_up(&self) -> bool {
        self.confirm_input && !self.rejects()
    }
}

pub(crate) fn assessment(
    signals: &Value,
    ua: &str,
    timing: Option<&Timing>,
    mode: Mode,
) -> Assessment {
    Assessment {
        score: super::score(signals, ua, timing, mode),
        confirm_input: mode == Mode::Invisible && needs_confirmation(signals),
    }
}

// The upstream external-cdp-input-shape-v1 observation was replicated in two
// paired form cohorts. Its full conjunction warrants a fresh interactive proof.
// Individual signals overlap with autofill, assistive input and anchor navigation.
fn needs_confirmation(signals: &Value) -> bool {
    let typing = &signals["formAnalysis"]["typing"];
    let scroll = &signals["behavioral"]["scrollMorphology"];
    let positive = |name: &str| typing[name].as_u64().is_some_and(|count| count > 0);
    positive("inputEvents")
        && positive("inputsWithoutKeys")
        && positive("inputsWithoutInputType")
        && positive("selectAllShortcuts")
        && typing["pasteEvents"].as_u64() == Some(0)
        && typing["pasteInputs"].as_u64() == Some(0)
        && scroll["gestures"].as_u64().is_some_and(|count| count >= 2)
        && scroll["instantRatio"]
            .as_f64()
            .is_some_and(|ratio| ratio > 0.5 && ratio <= 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn partial_form_observations_do_not_require_confirmation() {
        let signals = json!({
            "formAnalysis": {"typing": {"inputEvents": 5, "inputsWithoutKeys": 2,
                "inputsWithoutInputType": 2, "selectAllShortcuts": 1,
                "pasteEvents": 0, "pasteInputs": 0}},
            "behavioral": {"scrollMorphology": {"gestures": 2, "instantRatio": 1.0}}
        });
        assert!(needs_confirmation(&signals));
        for missing in [
            "inputEvents",
            "inputsWithoutKeys",
            "inputsWithoutInputType",
            "selectAllShortcuts",
            "pasteEvents",
            "pasteInputs",
        ] {
            let mut partial = signals.clone();
            partial["formAnalysis"]["typing"]
                .as_object_mut()
                .unwrap()
                .remove(missing);
            assert!(!needs_confirmation(&partial));
        }
        let mut paste = signals.clone();
        paste["formAnalysis"]["typing"]["pasteEvents"] = json!(1);
        assert!(!needs_confirmation(&paste));
        let mut ordinary_navigation = signals;
        ordinary_navigation["behavioral"]["scrollMorphology"]["instantRatio"] = json!(0.5);
        assert!(!needs_confirmation(&ordinary_navigation));
    }
}
