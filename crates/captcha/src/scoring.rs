//! Comment browser evidence, ported from WebDecoy v1.53.0 (LICENSE.upstream).
mod guest;
mod input;
pub(super) use guest::assessment;
#[cfg(test)]
mod tests;
use serde_json::Value;

fn number(value: &Value, key: &str) -> f64 {
    value[key].as_f64().unwrap_or(0.0)
}
fn includes(values: &Value, key: &str) -> bool {
    values
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v.as_str() == Some(key)))
}

#[derive(Default)]
struct Evidence(f64);
impl Evidence {
    fn add(&mut self, condition: bool, score: f64, confidence: f64) {
        if condition {
            self.0 += (1.0 - self.0) * score * confidence;
        }
    }
}

fn keyboard_only(s: &Value) -> bool {
    let b = &s["behavioral"];
    if number(b, "keyEvents") < 2.0 || number(b, "totalPoints") != 0.0 {
        return false;
    }
    let mut samples = number(b, "keyHoldSamples");
    let mut sum = samples * number(b, "keyHoldAvg");
    if let Some(fields) = s
        .pointer("/formAnalysis/textareaKeyboard")
        .and_then(Value::as_object)
    {
        for dwell in fields
            .values()
            .filter_map(|f| f["dwellTimes"].as_array())
            .flatten()
            .filter_map(Value::as_f64)
        {
            samples += 1.0;
            sum += dwell;
        }
    }
    samples < 3.0 || sum / samples >= 20.0
}

pub(super) fn score(s: &Value, ua: &str, timing: Option<&crate::Timing>, mode: crate::Mode) -> f64 {
    let widget = mode == crate::Mode::Checkbox;
    let e = &s["environmental"];
    let b = &s["behavioral"];
    let f = &b["inputForensics"];
    let cdp = &e["cdp"];
    if e["webdriver"] == true
        || (cdp["detected"] == true
            && ["chromedriver_cdc", "puppeteer_eval", "cdp_script_injection"]
                .iter()
                .any(|key| includes(&cdp["signals"], key)))
    {
        return 0.9;
    }
    let points = number(b, "totalPoints");
    let path = number(b, "trajectoryLength");
    let touch = number(b, "touchEvents") >= 3.0
        || ((number(b, "touchEvents") >= 1.0 || number(b, "touchTotalPoints") >= 1.0)
            && b["pointerHasNonMouseType"] == true);
    let keyboard = keyboard_only(s);
    let mouse = !touch && !keyboard;
    let tremor = b["microTremorScore"].as_f64().unwrap_or(0.5);
    let changes = b["directionChanges"].as_f64().unwrap_or(10.0);
    let overshoots = number(b, "overshootCorrections");
    let natural = tremor >= 0.5 && (overshoots >= 1.0 || number(b, "directionChanges") >= 10.0);

    let mut vision = Evidence::default();
    vision.add(widget && mouse && points < 5.0 && path < 10.0, 0.9, 0.85);
    vision.add(
        widget && mouse && number(b, "approachPoints") == 0.0,
        0.7,
        0.8,
    );
    vision.add(mouse && points >= 5.0 && tremor < 0.15, 0.7, 0.6);
    vision.add(
        mouse
            && number(b, "approachPoints") >= 5.0
            && number(b, "approachDirectness") > 0.95
            && !natural,
        0.5,
        0.5,
    );
    vision.add(
        widget && b["explorationRatio"].as_f64().unwrap_or(0.3) < 0.05 && path > 50.0,
        0.4,
        0.4,
    );
    vision.add(!touch && number(f, "teleportClicks") >= 1.0, 0.7, 0.7);
    vision.add(
        !keyboard
            && number(f, "cadenceEvents") >= 12.0
            && number(f, "cadenceSilentGaps") >= 3.0
            && number(f, "cadenceGapCV") > 2.5
            && number(f, "cadenceSilentRatio") > 0.6,
        0.6,
        0.5,
    );
    if let Some(t) = timing {
        let it = t.iterations as f64;
        let ms = t.duration;
        vision.add(it > 0.0 && ms > 0.0 && ms < it / 1000.0, 0.8, 0.7);
        vision.add(it > 0.0 && ms > it / 5.0, 0.6, 0.5);
    }

    let mut behavior = Evidence::default();
    behavior.add(mouse && points == 0.0, 0.8, 0.9);
    behavior.add(
        mouse && points > 0.0 && points < 10.0 && path < 30.0,
        0.6,
        0.7,
    );
    behavior.add(
        path > 50.0 && b["velocityVariance"].as_f64().unwrap_or(1.0) < 0.02 && !natural,
        0.6,
        0.6,
    );
    behavior.add(
        widget && overshoots == 0.0 && path > 200.0 && !natural,
        0.4,
        0.4,
    );
    let duration = number(b, "interactionDuration");
    behavior.add(duration > 0.0 && duration < 200.0, 0.7, 0.7);
    let rate = number(b, "mouseEventRate");
    behavior.add(rate > 200.0, 0.6, 0.5);
    behavior.add(rate > 0.0 && rate < 10.0 && !natural, 0.4, 0.4);
    behavior.add(
        number(b, "straightLineRatio") > 0.8 && path > 100.0,
        0.5,
        0.5,
    );
    behavior.add(points > 50.0 && changes < 3.0, 0.4, 0.4);

    let mut automation = Evidence::default();
    automation.add(number(&e["jsExecutionTime"], "mathOps") > 50.0, 0.3, 0.3);
    automation.add(
        e["rafConsistency"]["frameTimeVariance"]
            .as_f64()
            .is_some_and(|variance| variance < 0.1),
        0.5,
        0.4,
    );
    automation.add(
        b["eventDeltaVariance"].as_f64().unwrap_or(10.0) < 2.0 && points > 10.0,
        0.6,
        0.6,
    );
    let mut driver = Evidence::default();
    driver.add(
        !touch && number(f, "coalescedSamples") >= 20.0 && number(f, "coalescedMax") <= 1.0,
        0.8,
        0.6,
    );
    driver.add(
        !touch
            && number(f, "pointerMoveSamples") >= 20.0
            && number(f, "pointerMoveZeroRatio") > 0.9,
        0.6,
        0.5,
    );
    if cdp["detected"] == true
        && let Some(signals) = cdp["signals"].as_array()
    {
        driver.add(signals.len() >= 2, 0.8, 0.85);
        driver.add(signals.len() == 1, 0.6, 0.7);
    }

    let mut headless = Evidence::default();
    let flags = &e["automationFlags"];
    headless.add(flags["plugins"].as_f64() == Some(0.0), 0.6, 0.6);
    headless.add(flags["languages"] == false, 0.5, 0.5);
    let indicators = &e["headlessIndicators"];
    headless.add(indicators["hasOuterDimensions"] == false, 0.7, 0.7);
    headless.add(indicators["innerEqualsOuter"] == true, 0.4, 0.5);
    headless.add(indicators["notificationPermission"] == "denied", 0.3, 0.4);
    headless.add(
        includes(&e["stealthArtifacts"]["signals"], "tostring_proxied"),
        0.9,
        0.85,
    );
    headless.add(e["permissionProbe"]["contradiction"] == true, 0.85, 0.85);
    let renderer = e["webglInfo"]["renderer"]
        .as_str()
        .unwrap_or("")
        .to_lowercase();
    headless.add(
        renderer.contains("swiftshader") || renderer.contains("llvmpipe"),
        0.8,
        0.8,
    );
    let ua = ua.to_lowercase();
    headless.add(
        [
            "headless",
            "phantomjs",
            "selenium",
            "webdriver",
            "puppeteer",
            "playwright",
            "cypress",
            "nightwatch",
            "zombie",
            "electron",
        ]
        .iter()
        .any(|s| ua.contains(s)),
        0.9,
        0.9,
    );
    if e["playwright"]["detected"] == true
        && let Some(signals) = e["playwright"]["signals"].as_array()
    {
        for value in signals {
            let strength = match value.as_str() {
                Some("webdriver_configurable" | "chrome_runtime_missing") => continue,
                Some("playwright_globals") => 0.95,
                Some("webdriver_deleted") => 0.8,
                _ => 0.7,
            };
            headless.add(true, strength, 0.8);
        }
    }
    input::mobile(s, &ua, &mut headless, &mut behavior);
    input::form(s, &mut behavior, &mut automation);
    let mut bot = Evidence::default();
    bot.add(
        includes(&e["workerConsistency"]["mismatches"], "hardwareConcurrency"),
        0.45,
        0.85,
    );
    let mut fingerprint = Evidence::default();
    fingerprint.add(e["canvasHash"]["canvasStable"] == false, 0.35, 0.4);
    let corroboration = [vision.0, behavior.0, automation.0, driver.0]
        .iter()
        .filter(|v| **v >= 0.4 - 1e-9)
        .count();
    let score = vision.0 * 0.15
        + headless.0 * 0.15
        + automation.0 * 0.08
        + driver.0 * 0.12
        + behavior.0 * 0.18
        + fingerprint.0 * 0.08
        + bot.0 * 0.13;
    if corroboration >= 2 {
        score.max(0.6)
    } else {
        score
    }
}
