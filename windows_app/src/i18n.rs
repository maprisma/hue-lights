use std::sync::{LazyLock, RwLock};

use serde_json::Value;

pub const LANGUAGES: [(&str, &str); 8] = [
    ("en", "English"),
    ("de", "Deutsch"),
    ("fr", "Français"),
    ("es", "Español"),
    ("it", "Italiano"),
    ("pt", "Português"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
];

static CATALOGS: LazyLock<Value> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../translations/bundled.json"))
        .expect("invalid translations/bundled.json")
});

static ACTIVE_LANG: LazyLock<RwLock<&'static str>> =
    LazyLock::new(|| RwLock::new(detect_system_lang()));

static SYSTEM_LANG: LazyLock<&'static str> = LazyLock::new(detect_system_lang);

fn detect_system_lang() -> &'static str {
    let locale = sys_locale::get_locale().unwrap_or_else(|| "en".to_string());
    let code = locale
        .split(['-', '_', '.', '@'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("en", |(c, _)| *c)
}

pub fn system_language_name() -> &'static str {
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == *SYSTEM_LANG)
        .map_or("English", |(_, n)| *n)
}

pub fn set_language(pref: &str) {
    let resolved = if pref == "auto" || pref.is_empty() {
        *SYSTEM_LANG
    } else {
        LANGUAGES
            .iter()
            .find(|(c, _)| *c == pref)
            .map_or(*SYSTEM_LANG, |(c, _)| *c)
    };
    if let Ok(mut g) = ACTIVE_LANG.write() {
        *g = resolved;
    }
}

pub fn active_code() -> &'static str {
    *ACTIVE_LANG.read().unwrap_or_else(|e| e.into_inner())
}

pub fn translate(code: &str, key: &str) -> String {
    let val = &CATALOGS[code][key];
    val.as_str()
        .or_else(|| val.as_array().and_then(|a| a.last()).and_then(Value::as_str))
        .unwrap_or(key)
        .to_owned()
}

pub fn tr(key: &str) -> String {
    translate(active_code(), key)
}

pub fn trf(key: &str, args: &[String]) -> String {
    let code = active_code();
    let val = &CATALOGS[code][key];
    let tmpl = if code == "pl" && val.is_array() {
        let n = args.first().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
        let few = (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100));
        val[if few { 0 } else { 1 }]
            .as_str()
            .unwrap_or(key)
            .to_owned()
    } else {
        translate(code, key)
    };
    format_args(&tmpl, args)
}

fn format_args(text: &str, args: &[String]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some(end) = rest.find('}') {
            if let Ok(idx) = rest[1..end].parse::<usize>() {
                if let Some(val) = args.get(idx) {
                    out.push_str(val);
                    rest = &rest[end + 1..];
                    continue;
                }
            }
        }
        out.push('{');
        rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

pub fn error_text(code: &str, args: &[String], raw_error: &str) -> String {
    match code {
        "errPairFailed" => trf("Pairing failed: {0}", args),
        "errCannotReach" => trf("Cannot reach {0} ({1})", args),
        "errReply" => tr("The bridge sent a reply this app does not understand."),
        "errInternal" => trf("Something went wrong ({0})", args),
        "errCommand" => trf("Command failed ({0})", args),
        "errEnterIp" => tr("Enter the bridge's local IPv4 address"),
        "errNoPress" => tr("No button press seen. Press the round button on the bridge, then try again."),
        "errCert" => tr("The bridge certificate changed. Unpair and pair again if you replaced the bridge."),
        "errRejected" => tr("The bridge no longer accepts this app. Unpair and pair again."),
        "errUnreachable" => trf("Bridge not reachable ({0})", args),
        "errNotHue" => trf("{0} does not look like a Hue bridge", args),
        "errRuleCycle" => trf("Rule rejected ({0})", args),
        _ => {
            if raw_error.is_empty() {
                String::new()
            } else {
                tr(raw_error)
            }
        }
    }
}
