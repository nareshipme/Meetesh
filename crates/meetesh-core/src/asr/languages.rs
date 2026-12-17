//! The language the speech model is told to expect. Only Whisper takes one (Parakeet detects the language itself, and the
//! English-only models are always English); the choice lives in the `speech_language` setting.

/// The setting that holds the choice.
pub const SETTING: &str = "speech_language";

/// (code, English name, name in its own language). `auto` lets Whisper guess for every chunk of speech.
pub const LANGUAGES: &[(&str, &str, &str)] = &[
    ("auto", "Detect automatically", ""),
    ("en", "English", "English"),
    ("hi", "Hindi", "हिन्दी"),
    ("te", "Telugu", "తెలుగు"),
    ("zh", "Chinese", "中文"),
    ("fr", "French", "Français"),
];

/// A stored or typed code made safe: one of the codes above, `auto` for anything else.
pub fn normalize(code: &str) -> &'static str {
    let c = code.trim().to_lowercase();
    LANGUAGES.iter().map(|l| l.0).find(|l| *l == c).unwrap_or("auto")
}

/// What to hand to whisper.cpp: `None` for detecting automatically.
pub fn whisper_language(code: &str) -> Option<&'static str> {
    match normalize(code) {
        "auto" => None,
        other => Some(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_or_empty_means_automatic_and_codes_are_case_blind() {
        assert_eq!(normalize(""), "auto");
        assert_eq!(normalize("klingon"), "auto");
        assert_eq!(normalize(" TE "), "te");
        assert_eq!(whisper_language("auto"), None);
        assert_eq!(whisper_language("hi"), Some("hi"));
        assert_eq!(LANGUAGES.len(), 6);
    }
}
