//! Translate some Hindi, Telugu and mixed lines with the on-device model and print them (a manual check of
//! translation quality; the lines are written by hand, not recorded).
//!
//! `cargo run --release -p meetesh-core --features llm --example translate_check -- /path/to/gemma-4-E2B-it-Q4_K_M.gguf`

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use meetesh_core::assist::llama::LlamaAssistant;
use meetesh_core::assist::summary::SummaryRun;
use meetesh_core::assist::translate::{batches, translate_batch};

const LINES: &[&str] = &[
    "ठीक है, आज का लक्ष्य यह तय करना है कि नया ऑनबोर्डिंग फ्लो कब लॉन्च करना है।",
    "प्रिया, टेस्टिंग कहाँ तक पहुँची है?",
    "हाँ, अगर गुरुवार को एंड्रॉयड का टेस्ट सही रहा तो शुक्रवार ठीक है, वरना सोमवार।",
    "मार्कस, रिलीज़ नोट्स तुम लिखोगे?",
    "సరే, ఈ రోజు లక్ష్యం కొత్త ఆన్‌బోర్డింగ్ ఫ్లోను ఎప్పుడు లాంచ్ చేయాలో నిర్ణయించడం.",
    "ప్రియా, టెస్టింగ్ ఎంత వరకు వచ్చింది?",
    "గురువారం ఆండ్రాయిడ్ పరీక్ష సరిగ్గా వస్తే శుక్రవారం సరే, లేకపోతే సోమవారం.",
    "అవును, గురువారం మధ్యాహ్నానికి రిలీజ్ నోట్స్ సిద్ధం చేస్తాను.",
    "Okay so the release notes నేను Thursday లోపు పంపిస్తాను, then we can launch.",
    "हम क्लाइंट को demo दिखाएंगे next week, तब तक budget approve हो जाना चाहिए।",
];

fn main() {
    let path = std::env::args().nth(1).expect("model path");
    let model = LlamaAssistant::load("gemma-4-e2b-it", std::path::Path::new(&path), 4096).expect("load model");
    let run = SummaryRun::plain(Arc::new(AtomicBool::new(false)));
    let lines: Vec<(i64, String)> = LINES.iter().enumerate().map(|(i, l)| (i as i64, l.to_string())).collect();
    for batch in batches(&lines) {
        let started = std::time::Instant::now();
        let done = translate_batch(&model, &run, &batch).expect("translate");
        println!("--- batch of {} lines, {} answered, {:.1} s", batch.len(), done.len(), started.elapsed().as_secs_f32());
        for (id, text) in &batch {
            let t = done.iter().find(|d| d.0 == *id).map(|d| d.1.as_str()).unwrap_or("(no answer)");
            println!("{text}\n  => {t}");
        }
    }
}
