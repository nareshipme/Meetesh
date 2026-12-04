//! The word arithmetic behind tracks of work: what a stretch of conversation is about, how alike two stretches
//! are, and where one topic ends and the next begins. Plain keyword statistics (TF-IDF and cosine), no model, so
//! it is fast, deterministic and testable. A model can improve names and summaries on top (see `TrackModel`).

use std::collections::HashMap;

use crate::assist::memory::STOPWORDS;

/// Word counts of a text.
pub type Counts = HashMap<String, f32>;

/// The words that say what a text is about: lowercase, at least four letters, not common words, not numbers,
/// with a plural "s" removed so "contracts" and "contract" are the same word.
pub fn terms(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter_map(|raw| {
            let w = raw.to_lowercase();
            if w.chars().count() < 4 || w.chars().all(|c| c.is_ascii_digit()) || STOPWORDS.contains(&w.as_str()) {
                return None;
            }
            Some(match w.strip_suffix('s') {
                Some(s) if w.chars().count() > 4 && !w.ends_with("ss") => s.to_string(),
                _ => w,
            })
        })
        .collect()
}

pub fn counts(text: &str) -> Counts {
    let mut c = Counts::new();
    for t in terms(text) {
        *c.entry(t).or_default() += 1.0;
    }
    c
}

/// How rare each word is across `docs` (a word in every document says little).
pub struct Idf {
    n: f32,
    df: HashMap<String, f32>,
}

impl Idf {
    pub fn new<'a>(docs: impl IntoIterator<Item = &'a Counts>) -> Self {
        let mut df: HashMap<String, f32> = HashMap::new();
        let mut n = 0.0;
        for d in docs {
            n += 1.0;
            for w in d.keys() {
                *df.entry(w.clone()).or_default() += 1.0;
            }
        }
        Idf { n, df }
    }

    fn weight(&self, w: &str) -> f32 {
        let df = self.df.get(w).copied().unwrap_or(0.0);
        (1.0 + (self.n + 1.0) / (df + 1.0)).ln()
    }
}

/// Cosine similarity of two texts' TF-IDF vectors, 0 (nothing in common) to 1 (same words).
pub fn cosine(a: &Counts, b: &Counts, idf: &Idf) -> f32 {
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (w, ca) in a {
        let x = (1.0 + ca.ln()) * idf.weight(w);
        na += x * x;
        if let Some(cb) = b.get(w) {
            dot += x * (1.0 + cb.ln()) * idf.weight(w);
        }
    }
    for (w, cb) in b {
        let y = (1.0 + cb.ln()) * idf.weight(w);
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// The `n` words that best describe a text, most telling first.
pub fn top_terms(c: &Counts, idf: &Idf, n: usize) -> Vec<String> {
    let mut v: Vec<(&String, f32)> = c.iter().map(|(w, c)| (w, c * idf.weight(w))).collect();
    v.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap().then(a.0.cmp(b.0)));
    v.into_iter().take(n).map(|(w, _)| w.clone()).collect()
}

/// Where the topic changes in a list of lines: indices `i` such that a new topic starts at line `i`.
/// Compares the `window` lines before and after every gap; a clear drop in likeness that is also the
/// lowest point nearby is a boundary, provided both parts keep at least `min_lines` lines.
pub fn boundaries(lines: &[&str], window: usize, min_lines: usize, drop_below: f32) -> Vec<usize> {
    let n = lines.len();
    if n < 2 * min_lines {
        return vec![];
    }
    let blocks: Vec<Counts> = lines.iter().map(|l| counts(l)).collect();
    let merge = |range: std::ops::Range<usize>| -> Counts {
        let mut c = Counts::new();
        for i in range {
            for (w, x) in &blocks[i] {
                *c.entry(w.clone()).or_default() += x;
            }
        }
        c
    };
    let idf = Idf::new(blocks.iter());
    // likeness at the gap before line i
    let mut sim = vec![1.0f32; n];
    for i in 1..n {
        let a = merge(i.saturating_sub(window)..i);
        let b = merge(i..(i + window).min(n));
        sim[i] = cosine(&a, &b, &idf);
    }
    let mut out: Vec<usize> = vec![];
    let mut last = 0usize;
    for i in min_lines..=(n - min_lines) {
        if i < last + min_lines {
            continue;
        }
        let lo = i.saturating_sub(window / 2).max(1);
        let hi = (i + window / 2).min(n - 1);
        let local_min = (lo..=hi).all(|j| sim[i] <= sim[j]);
        if sim[i] < drop_below && local_min {
            out.push(i);
            last = i;
        }
    }
    out
}
