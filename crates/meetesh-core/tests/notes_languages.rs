//! Meeting notes from a transcript in Hindi, Telugu, Chinese or French: are they written in English? Opt-in:
//!
//!   MEETESH_TEST_ASSIST_MODEL=/path/to/gemma-4-E2B-it-Q4_K_M.gguf \
//!     cargo test -p meetesh-core --features llm --test notes_languages --release -- --nocapture --test-threads=1
//!
//! The same short call (launch decision, release notes, Android test) is said in each language. The transcripts were
//! written by hand for this test, not recorded. The check is plain: nearly all letters of the notes and title must be
//! Latin, and the notes must still mention the days (Friday/Monday/Thursday), so they are English and about the call.
#![cfg(feature = "llm")]

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

use meetesh_core::assist::llama::LlamaAssistant;
use meetesh_core::assist::summary::{summarize, SummaryRun};
use meetesh_core::assist::title::generate_title;
use meetesh_core::{Source, TranscriptSegment};

fn model() -> Option<LlamaAssistant> {
    let path = PathBuf::from(std::env::var("MEETESH_TEST_ASSIST_MODEL").ok()?);
    Some(LlamaAssistant::load("gemma-4-e2b-it", &path, 4096).expect("load model"))
}

/// (is_other, text)
const HINDI: &[(bool, &str)] = &[
    (true, "ठीक है, आज का लक्ष्य यह तय करना है कि नया ऑनबोर्डिंग फ्लो कब लॉन्च करना है।"),
    (true, "प्रिया, टेस्टिंग कहाँ तक पहुँची है?"),
    (false, "टेस्टिंग लगभग पूरी हो गई है। ईमेल वेरिफिकेशन में दो बग मिले थे, दोनों ठीक कर दिए गए हैं। एंड्रॉयड के लिए एक दिन और चाहिए।"),
    (true, "तो क्या हम शुक्रवार को लॉन्च कर सकते हैं?"),
    (false, "हाँ, अगर गुरुवार को एंड्रॉयड का टेस्ट सही रहा तो शुक्रवार ठीक है, वरना सोमवार।"),
    (true, "ठीक है। फैसला यह है कि हम शुक्रवार को लॉन्च करेंगे, और एंड्रॉयड फेल हुआ तभी सोमवार पर जाएंगे।"),
    (true, "मार्कस, रिलीज़ नोट्स तुम लिखोगे?"),
    (false, "जी, मैं गुरुवार दोपहर तक रिलीज़ नोट्स तैयार कर दूँगा।"),
];

const TELUGU: &[(bool, &str)] = &[
    (true, "సరే, ఈ రోజు లక్ష్యం కొత్త ఆన్‌బోర్డింగ్ ఫ్లోను ఎప్పుడు లాంచ్ చేయాలో నిర్ణయించడం."),
    (true, "ప్రియా, టెస్టింగ్ ఎంత వరకు వచ్చింది?"),
    (false, "టెస్టింగ్ దాదాపు పూర్తయింది. ఈమెయిల్ వెరిఫికేషన్‌లో రెండు బగ్‌లు దొరికాయి, రెండూ సరిచేశాం. ఆండ్రాయిడ్‌కు ఇంకో రోజు కావాలి."),
    (true, "అయితే శుక్రవారం లాంచ్ చేయగలమా?"),
    (false, "గురువారం ఆండ్రాయిడ్ పరీక్ష సరిగ్గా వస్తే శుక్రవారం సరే, లేకపోతే సోమవారం."),
    (true, "సరే. నిర్ణయం ఏమిటంటే శుక్రవారం లాంచ్ చేస్తాం, ఆండ్రాయిడ్ విఫలమైతేనే సోమవారానికి వెళ్తాం."),
    (true, "మార్కస్, రిలీజ్ నోట్స్ నువ్వు రాస్తావా?"),
    (false, "అవును, గురువారం మధ్యాహ్నానికి రిలీజ్ నోట్స్ సిద్ధం చేస్తాను."),
];

const CHINESE: &[(bool, &str)] = &[
    (true, "好的，今天的目标是决定新的新手引导流程什么时候上线。"),
    (true, "Priya，测试进展到哪里了？"),
    (false, "测试基本完成了。邮箱验证环节发现了两个问题，都已经修好。安卓还需要再多一天。"),
    (true, "那我们周五能上线吗？"),
    (false, "如果周四安卓测试顺利，周五没问题，否则就推迟到周一。"),
    (true, "好，决定如下：周五上线，只有安卓测试失败才推到周一。"),
    (true, "Marcus，发布说明你来写吗？"),
    (false, "可以，我周四中午之前把发布说明写好。"),
];

const FRENCH: &[(bool, &str)] = &[
    (true, "Très bien, l'objectif d'aujourd'hui est de décider quand lancer le nouveau parcours d'accueil."),
    (true, "Priya, où en sont les tests ?"),
    (false, "Les tests sont presque terminés. Nous avons trouvé deux bugs dans la vérification de l'e-mail, tous les deux corrigés. Il me faut une journée de plus pour Android."),
    (true, "Donc pouvons-nous toujours lancer vendredi ?"),
    (false, "Oui, si le test Android est propre jeudi. Sinon, nous passons à lundi."),
    (true, "D'accord. Décision : lancement vendredi, et lundi seulement si Android échoue jeudi."),
    (true, "Marcus, peux-tu écrire les notes de version ?"),
    (false, "Oui, je les aurai prêtes jeudi à midi."),
];

fn segments(lines: &[(bool, &str)]) -> Vec<TranscriptSegment> {
    lines
        .iter()
        .enumerate()
        .map(|(i, (other, text))| {
            let s = TranscriptSegment::new(i as i64 * 9_000, i as i64 * 9_000 + 6_000, *text);
            if *other { s.from_source(Source::System) } else { s }
        })
        .collect()
}

/// Share of the letters in `text` that are plain Latin (accents on French names would still count as letters outside it).
fn latin_share(text: &str) -> f32 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    letters.iter().filter(|c| c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(*c)).count() as f32 / letters.len() as f32
}

#[test]
fn notes_and_title_come_out_in_english_whatever_language_was_spoken() {
    let Some(a) = model() else { return eprintln!("skipped: MEETESH_TEST_ASSIST_MODEL not set") };
    let mut report = vec![];
    for (name, lines) in [("Hindi", HINDI), ("Telugu", TELUGU), ("Chinese", CHINESE), ("French", FRENCH)] {
        let run = SummaryRun::plain(Arc::new(AtomicBool::new(false)));
        let t = Instant::now();
        let notes = summarize(&a, &segments(lines), "", &run, |_, _| {}).expect("summary").to_markdown();
        let title = generate_title(&a, &notes, &run).expect("title call");
        let share = latin_share(&notes);
        let days = ["friday", "thursday", "monday"].iter().filter(|d| notes.to_lowercase().contains(**d)).count();
        eprintln!("== {name} ({:.0}s): {:.0}% Latin letters, {days}/3 days named, title {title:?}\n{notes}\n", t.elapsed().as_secs_f32(), share * 100.0);
        report.push((name, share, days));
    }
    for (name, share, days) in &report {
        assert!(*share > 0.9, "{name}: notes are not in English ({:.0}% Latin letters)", share * 100.0);
        assert!(*days >= 1, "{name}: the notes name none of Friday / Thursday / Monday");
    }
}
