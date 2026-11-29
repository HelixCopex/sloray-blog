//! FCaptcha mobile and text-input detectors (see LICENSE.upstream).
use super::{Evidence, number};
use serde_json::Value;

pub(super) fn mobile(s: &Value, ua: &str, headless: &mut Evidence, behavior: &mut Evidence) {
    let b = &s["behavioral"];
    let touch = number(b, "touchTotalPoints");
    if ["mobile", "android", "iphone", "ipad", "ipod"]
        .iter()
        .any(|kind| ua.contains(kind))
    {
        let contacts = b["touchTotalPoints"]
            .as_f64()
            .unwrap_or_else(|| number(b, "touchEvents"));
        if contacts >= 5.0 {
            behavior.add(
                number(b, "touchForceVariance") == 0.0 && number(b, "touchForceMax") > 0.0,
                0.75,
                0.85,
            );
            behavior.add(b["touchForceAllOne"] == true, 0.8, 0.9);
            behavior.add(
                number(b, "touchRadiusVariance") == 0.0 && number(b, "touchRadiusMax") > 0.0,
                0.7,
                0.8,
            );
            behavior.add(number(b, "touchUniqueIdentifiers") == 0.0, 0.6, 0.7);
        }
        let sensor = &s["environmental"]["sensor"];
        headless.add(
            number(sensor, "motionEventCount") >= 10.0
                && number(sensor, "motionAccelVariance") < 0.01,
            0.7,
            0.8,
        );
        headless.add(
            number(sensor, "orientationEventCount") >= 10.0
                && number(sensor, "orientationVariance") < 0.01,
            0.6,
            0.7,
        );
    }
    behavior.add(
        touch >= 20.0 && number(b, "touchStraightLineRatio") > 0.85,
        0.65,
        0.75,
    );
    behavior.add(
        touch >= 30.0 && number(b, "touchMicroTremorScore") < 0.05,
        0.55,
        0.65,
    );
    behavior.add(
        touch >= 30.0 && number(b, "touchDirectionChanges") == 0.0,
        0.5,
        0.6,
    );
}

pub(super) fn form(s: &Value, behavior: &mut Evidence, automation: &mut Evidence) {
    let b = &s["behavioral"];
    let env = &s["environmental"];
    let form = &s["formAnalysis"];
    let typing = &form["typing"];
    let paste = number(typing, "pasteEvents") > 0.0 || number(typing, "pasteInputs") > 0.0;
    if !paste && let Some(fields) = form["textareaKeyboard"].as_object() {
        let mechanical = fields.values().any(|field| {
            if number(field, "keyCount") < 10.0 || number(field, "pasteCount") > 0.0 {
                return false;
            }
            let Some(dwells) = field["dwellTimes"].as_array() else {
                return false;
            };
            let avg = dwells.iter().filter_map(Value::as_f64).sum::<f64>() / dwells.len() as f64;
            avg < 35.0
                && field["avgKeyInterval"].as_f64().is_some_and(|v| v < 40.0)
                && field["keyIntervalVariance"]
                    .as_f64()
                    .is_some_and(|v| v < 200.0)
        });
        behavior.add(mechanical, 0.6, 0.6);
    }
    let platform = env["navigator"]["platform"]
        .as_str()
        .unwrap_or("")
        .to_lowercase();
    let apple = ["mac", "ipad", "iphone", "ipod"]
        .iter()
        .any(|v| platform.starts_with(v));
    let windows = platform.starts_with("win");
    let ctrl = number(typing, "pasteShortcutControl");
    let meta = number(typing, "pasteShortcutMeta");
    automation.add(
        paste && ((apple && ctrl > 0.0 && meta == 0.0) || (windows && meta > 0.0 && ctrl == 0.0)),
        0.7,
        0.8,
    );
    automation.add(
        !paste
            && number(typing, "inputsWithoutInputType") > 0.0
            && number(typing, "inputsWithoutKeys") > 0.0,
        0.5,
        0.4,
    );
    let scroll = &b["scrollMorphology"];
    automation.add(
        number(b, "keyEvents") == 0.0
            && number(scroll, "samples") >= 2.0
            && number(scroll, "maxStep") > 400.0,
        0.5,
        0.5,
    );
    let fonts = &env["fontsInfo"];
    let mac_fonts = fonts["hasSFPro"] == true || fonts["hasMenlo"] == true;
    let win_fonts = fonts["hasSegoeUI"] == true || fonts["hasCalibri"] == true;
    automation.add(
        fonts["supported"] != false
            && number(fonts, "count") >= 3.0
            && ((apple && win_fonts && !mac_fonts) || (windows && mac_fonts && !win_fonts)),
        0.5,
        0.5,
    );
}
