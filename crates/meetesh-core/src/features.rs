//! The features a person can switch on or off, one list for the whole app.
//!
//! A feature is a thing Meetesh does by itself or offers (hints, automatic notes, listening without
//! start and stop, ...). Each has a name, a plain description, a default, and what it depends on. This
//! module holds that list and the rules (a feature whose dependency is off is *blocked*, not silently
//! off), so they are tested without a window. Where a switch is stored, and what turning it off stops,
//! is the app shell's job; every use of a feature in the shell asks the one question "is it active?".

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Group {
    Recording,
    Hints,
    Notes,
    Privacy,
}

/// One switchable feature.
#[derive(Debug, Clone, Copy)]
pub struct Feature {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub group: Group,
    pub default_on: bool,
    /// Features that must be active for this one to do anything.
    pub needs: &'static [&'static str],
    /// Set when turning it **on** needs setup that happens somewhere else (a key, a consent notice).
    /// Turning it off is always possible here.
    pub setup: Option<&'static str>,
    /// What leaves the device or is kept, when that is not "nothing".
    pub privacy: Option<&'static str>,
}

pub const FEATURES: &[Feature] = &[
    Feature {
        id: "system_audio",
        name: "Hear the other participants",
        description: "Record what this computer plays (a call) as a second track, so the transcript can say You and Others.",
        group: Group::Recording,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: Some("Records everything this computer plays during a meeting. Tell the people on the call."),
    },
    Feature {
        id: "listen_mode",
        name: "Listen for meetings by itself",
        description: "While the app is open, notice when people start talking and record the meeting without you pressing anything; stop after a long silence. Nothing is saved while nobody talks.",
        group: Group::Recording,
        default_on: false,
        needs: &[],
        setup: Some("Turn it on from the bar at the top of the window: it asks you to confirm what listening does."),
        privacy: Some("The microphone stays open whenever the app is open and listening is on, so anyone talking nearby can be recorded."),
    },
    Feature {
        id: "speaker_labels",
        name: "Tell the speakers apart",
        description: "After a meeting, work out who spoke which line and show Speaker 1, Speaker 2 instead of just Others. Needs the speaker model (384 MB, in Settings > Models). The audio is looked at on this device, and is kept until this is done.",
        group: Group::Notes,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "people",
        name: "Remember voices",
        description: "Recognise a voice you have named in an earlier meeting and suggest the name again (you confirm each time). Keeps a numeric voice fingerprint for each person you choose to remember, on this computer only.",
        group: Group::Privacy,
        default_on: true,
        needs: &["speaker_labels"],
        setup: Some("On by default, but nothing is kept until you install the voice fingerprint model and name a speaker. Settings > People explains what is kept and lets you turn it off and delete everything."),
        privacy: Some("A voice fingerprint is biometric data in some places. It stays on this computer and can be deleted at any time; nothing is sent anywhere."),
    },
    Feature {
        id: "tracks",
        name: "Threads",
        description: "Keep a running summary, open action items and a priority for each thread of work that comes back across meetings (\"the vendor contract\", \"the launch\"). You add threads or ask Meetesh to find them; you can rename, merge, split, remove and undo. Runs on this computer.",
        group: Group::Notes,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "auto_tracks",
        name: "Find threads after every meeting",
        description: "Look for threads by itself when a meeting's notes are written. Off by default: use Find threads on the Threads page when you want it, and add threads yourself. Runs on this computer.",
        group: Group::Notes,
        default_on: false,
        needs: &["tracks"],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "live_widget",
        name: "Floating live transcript",
        description: "A small window you can pop out from the live screen that stays on top of other apps and shows the last lines of the transcript. Off by default: if you share your screen, everyone who sees it sees the window too, so it is only opened when you press the button. Needs no extra system permission.",
        group: Group::Notes,
        default_on: false,
        needs: &[],
        setup: None,
        privacy: Some("The window shows live text on your screen; it can appear in a screen share or recording. Nothing is sent anywhere."),
    },
    Feature {
        id: "mcp",
        name: "Let other apps read my meetings",
        description: "Lets an AI app you set up (Claude Desktop, Cursor, ...) ask Meetesh for your meetings, live captions, notes and search, through MCP, a command or a local web address. Read-only: it cannot start or stop recording or change anything.",
        group: Group::Privacy,
        default_on: false,
        needs: &[],
        setup: Some("Turn it on under Settings > Other apps: it shows what the connected app can see and the line to add to it."),
        privacy: Some("Any program that can run Meetesh on this computer can then read your meeting transcripts and notes while this is on. What the AI app does with them is decided by that app and its provider."),
    },
    Feature {
        id: "live_hints",
        name: "Hints",
        description: "A Hint button (and shortcut) that writes a short suggestion from the last few minutes, using the on-device model.",
        group: Group::Hints,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "auto_hints",
        name: "Automatic hints",
        description: "Offers a hint by itself when the other side asks a question, and optionally after a pause.",
        group: Group::Hints,
        default_on: false,
        needs: &["live_hints"],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "chat",
        name: "Chat with Meetesh",
        description: "Ask questions about your meetings, and about the one being recorded, and get answers with the places they came from. Uses the on-device model unless online notes are on.",
        group: Group::Notes,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "hint_memory",
        name: "Hints remember earlier meetings",
        description: "Lets a hint use short excerpts from your other meetings when they talk about the same thing.",
        group: Group::Hints,
        default_on: true,
        needs: &["live_hints"],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "live_points",
        name: "Live points",
        description: "A short list of what is being discussed, updated about once a minute while recording. Uses the processor for part of each minute.",
        group: Group::Hints,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "auto_notes",
        name: "Write notes automatically",
        description: "After a meeting, write its summary, decisions and action items by itself. Off: only when you click \"Write meeting notes\".",
        group: Group::Notes,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "auto_titles",
        name: "Name meetings from their notes",
        description: "Give a meeting a short title from its notes, unless you named it yourself.",
        group: Group::Notes,
        default_on: true,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "auto_category",
        name: "Suggest a category for each meeting",
        description: "After a meeting's notes are written, work out a category (Stand-up, 1:1, Planning, ...) from its title and opening words and show it on the meeting for you to accept or dismiss. It never sets a category by itself.",
        group: Group::Notes,
        default_on: false,
        needs: &[],
        setup: None,
        privacy: None,
    },
    Feature {
        id: "online_notes",
        name: "Write notes with an online model",
        description: "Use a bigger online model (OpenRouter, Sarvam, ...) for meeting notes and titles.",
        group: Group::Privacy,
        default_on: false,
        needs: &[],
        setup: Some("Set up the provider, key and consent under Settings > Meeting notes written online."),
        privacy: Some("Sends the transcript text of a meeting to the provider you choose. Audio is never sent."),
    },
];

pub fn get(id: &str) -> Option<&'static Feature> {
    FEATURES.iter().find(|f| f.id == id)
}

/// A feature as shown: its switch, and whether it is actually working.
#[derive(Debug, Clone, Serialize)]
pub struct FeatureState {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub group: Group,
    /// The switch.
    pub on: bool,
    /// On, and everything it needs is active too.
    pub active: bool,
    /// Name of the first feature it needs that is not active (when `on` but not `active`).
    pub blocked_by: Option<&'static str>,
    /// The switch can be turned on from the list. False when it needs setup elsewhere, or is blocked.
    pub can_turn_on: bool,
    pub setup: Option<&'static str>,
    pub privacy: Option<&'static str>,
}

/// Is `id` working? On, and each feature it needs working too. An unknown id is not active.
pub fn is_active(id: &str, is_on: &dyn Fn(&Feature) -> bool) -> bool {
    get(id).is_some_and(|f| is_on(f) && f.needs.iter().all(|n| is_active(n, is_on)))
}

/// Every feature with its switch and whether it is working. `is_on` reads a feature's stored switch
/// (the default when nothing is stored).
pub fn describe(is_on: &dyn Fn(&Feature) -> bool) -> Vec<FeatureState> {
    FEATURES
        .iter()
        .map(|f| {
            let on = is_on(f);
            let blocker = f.needs.iter().find(|n| !is_active(n, is_on)).and_then(|n| get(n)).map(|n| n.name);
            FeatureState {
                id: f.id,
                name: f.name,
                description: f.description,
                group: f.group,
                on,
                active: on && blocker.is_none(),
                blocked_by: if on { blocker } else { None },
                can_turn_on: f.setup.is_none() && blocker.is_none(),
                setup: f.setup,
                privacy: f.privacy,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Switches as stored; anything missing takes the default.
    fn stored(pairs: &[(&str, bool)]) -> impl Fn(&Feature) -> bool {
        let m: HashMap<String, bool> = pairs.iter().map(|(k, v)| (k.to_string(), *v)).collect();
        move |f| m.get(f.id).copied().unwrap_or(f.default_on)
    }

    fn state(list: &[FeatureState], id: &str) -> FeatureState {
        list.iter().find(|s| s.id == id).unwrap().clone()
    }

    #[test]
    fn ids_are_unique_and_every_dependency_exists() {
        for f in FEATURES {
            assert_eq!(FEATURES.iter().filter(|o| o.id == f.id).count(), 1, "{}", f.id);
            for n in f.needs {
                assert!(get(n).is_some(), "{} needs unknown {n}", f.id);
                assert_ne!(*n, f.id);
            }
            assert!(!f.name.is_empty() && !f.description.is_empty());
        }
    }

    #[test]
    fn nothing_that_sends_text_online_is_on_by_default() {
        for f in FEATURES.iter().filter(|f| f.id == "online_notes") {
            assert!(!f.default_on);
        }
        // anything with a privacy note that is on by default is local recording, not sending
        assert!(FEATURES.iter().filter(|f| f.privacy.is_some() && f.default_on).all(|f| f.id == "system_audio" || f.id == "people"));
        // listening without start and stop is never on until the person confirms it
        let l = get("listen_mode").unwrap();
        assert!(!l.default_on && l.setup.is_some());
    }

    #[test]
    fn defaults_match_how_the_app_behaved_before_the_list_existed() {
        let d = describe(&stored(&[]));
        for (id, on) in [("speaker_labels", true), ("people", true), ("mcp", false), ("listen_mode", false), ("live_hints", true), ("live_points", true), ("auto_notes", true), ("auto_titles", true), ("tracks", true), ("auto_tracks", false), ("live_widget", false), ("hint_memory", true), ("chat", true), ("system_audio", true), ("auto_hints", false), ("online_notes", false)] {
            assert_eq!(state(&d, id).on, on, "{id}");
        }
        // everything that is on and has no dependency problem is working
        assert!(d.iter().filter(|s| s.on).all(|s| s.active));
    }

    #[test]
    fn turning_hints_off_blocks_what_depends_on_them() {
        let d = describe(&stored(&[("live_hints", false), ("auto_hints", true)]));
        let hints = state(&d, "live_hints");
        assert!(!hints.on && !hints.active);
        // automatic hints stay switched on, but are not working, and say why
        let auto = state(&d, "auto_hints");
        assert!(auto.on && !auto.active);
        assert_eq!(auto.blocked_by, Some("Hints"));
        assert!(!auto.can_turn_on, "cannot be switched on while Hints is off");
        // so does remembering earlier meetings
        assert!(!state(&d, "hint_memory").active);
        // live points do not depend on the Hint button
        assert!(state(&d, "live_points").active);
        assert!(!is_active("auto_hints", &stored(&[("live_hints", false), ("auto_hints", true)])));
        assert!(is_active("auto_hints", &stored(&[("auto_hints", true)])));
    }

    #[test]
    fn a_feature_that_needs_setup_cannot_be_switched_on_from_the_list() {
        let d = describe(&stored(&[]));
        let online = state(&d, "online_notes");
        assert!(!online.can_turn_on);
        assert!(online.setup.unwrap().contains("Settings"));
        assert!(online.privacy.unwrap().contains("transcript"));
        // but a plain feature can
        assert!(state(&d, "auto_notes").can_turn_on);
        assert!(!state(&d, "listen_mode").can_turn_on && state(&d, "listen_mode").setup.is_some());
    }

    #[test]
    fn an_unknown_feature_is_never_active() {
        assert!(!is_active("nonsense", &stored(&[])));
        assert!(get("nonsense").is_none());
    }
}
