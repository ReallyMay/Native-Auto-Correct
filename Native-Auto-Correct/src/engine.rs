//! Platform-independent typing logic. It sees one key at a time and says what to change.
use std::collections::{HashMap, HashSet};

const SLANG: &str = include_str!("../slang.txt");
const TYPING_TYPOS: &str = include_str!("../typing_typos.txt");

/// Real words that may also be a contraction with the apostrophe left out.
/// These are only offered, never applied without being asked.
const VARIANTS: [(&str, &str); 10] = [
    ("its", "it's"), ("were", "we're"), ("well", "we'll"), ("ill", "I'll"), ("hell", "he'll"),
    ("shell", "she'll"), ("shed", "she'd"), ("wed", "we'd"), ("id", "I'd"), ("lets", "let's"),
];

fn variant(word: &str) -> Option<&'static str> {
    let lower = word.to_lowercase();
    VARIANTS.iter().find(|v| v.0 == lower).map(|v| v.1)
}

/// Fixes that work before the big list is downloaded.
const BUILTIN: &str = "teh->the
adn->and
recieve->receive
dont->don't
doesnt->doesn't
didnt->didn't
isnt->isn't
arent->aren't
wasnt->wasn't
werent->weren't
cant->can't
couldnt->couldn't
wouldnt->wouldn't
shouldnt->shouldn't
havent->haven't
hasnt->hasn't
im->I'm
ive->I've
youre->you're
theyre->they're
thats->that's
whats->what's
wont->won't
hes->he's
shes->she's
theres->there's
heres->here's
wheres->where's
hows->how's
youll->you'll
theyll->they'll
itll->it'll
youve->you've
weve->we've
theyve->they've
youd->you'd
theyd->they'd
wouldve->would've
couldve->could've
shouldve->should've
aint->ain't
mustnt->mustn't
yall->y'all";

#[derive(Default)]
pub struct Dictionary {
    typos: HashMap<String, Vec<String>>,
    words: Vec<String>, // most frequent first
    masks: Vec<u32>,    // letters in each word
    known: HashSet<String>,
    blocked: HashSet<String>,
}

impl Dictionary {
    pub fn new(typo_list: &str, word_list: &str) -> Self {
        let mut d = Dictionary::default();
        d.add_typos(BUILTIN);
        d.add_typos(TYPING_TYPOS);
        d.add_typos(typo_list);
        let words = word_list.lines().map(str::trim).filter(|w| !w.is_empty());
        for w in words {
            if !d.typos.contains_key(w) && d.known.insert(w.to_string()) {
                d.words.push(w.to_string());
                d.masks.push(letters(w.as_bytes()));
            }
        }
        d
    }

    /// Adds contractions ("youre") and the list of real words that must never be changed.
    pub fn with_language(mut self, contractions: &str, dictionary: &str) -> Self {
        self.add_typos(contractions);
        self.known.extend(dictionary.lines().chain(SLANG.lines()).map(|w| w.trim().to_string()));
        self.words.retain(|w| !self.typos.contains_key(w));
        self.masks = self.words.iter().map(|w| letters(w.as_bytes())).collect();
        self
    }

    /// The best guess for a word with no sure fix: the first suggestion.
    fn guess(&self, word: &str) -> Option<String> {
        let lower = word.to_lowercase();
        if lower.chars().count() < 3 || !lower.chars().all(char::is_alphabetic) {
            return None;
        }
        let listed = self.typos.get(&lower).is_some_and(|f| f.len() > 1);
        if self.blocked.contains(&lower) { return None; }
        if !listed && self.known.contains(&lower) {
            return None;
        }
        self.suggest(word).into_iter().next()
    }

    /// Accepts `typo->fix` or `typo->fix1, fix2`; any other line is ignored,
    /// so a saved copy of the whole web page works too.
    fn add_typos(&mut self, text: &str) {
        for line in text.lines() {
            let line = line.replace("-&gt;", "->").replace("<pre>", "").replace("</pre>", "");
            let Some((typo, fixes)) = line.split_once("->") else { continue };
            let typo = typo.trim().to_lowercase();
            if typo.is_empty() || !typo.chars().all(is_word_char) {
                continue;
            }
            let fixes: Vec<String> = fixes
                .split(',')
                .map(str::trim)
                .filter(|f| !f.is_empty() && f.chars().all(|c| is_word_char(c) || c == ' ' || c == '-'))
                .map(String::from)
                .collect();
            if !fixes.is_empty() {
                self.typos.insert(typo, fixes);
            }
        }
    }

    /// Adds custom vocabulary and persistently rejected automatic corrections.
    pub fn with_profile(mut self, personal_words: impl IntoIterator<Item = String>, rejected: impl IntoIterator<Item = String>) -> Self {
        self.known.extend(personal_words.into_iter().map(|w| w.to_lowercase()));
        self.blocked.extend(rejected.into_iter().map(|line| line.split_once("->").map(|p| p.0.to_lowercase()).unwrap_or_default()).filter(|w| !w.is_empty()));
        self
    }

    pub fn typo_count(&self) -> usize {
        self.typos.len()
    }

    /// Only unambiguous entries are replaced automatically.
    fn fix(&self, word: &str) -> Option<&str> {
        let lower = word.to_lowercase();
        if self.blocked.contains(&lower) || self.known.contains(&lower) { return None; }
        match self.typos.get(&lower)?.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        let lower = word.to_lowercase();
        if lower.chars().count() < 2 {
            return Vec::new();
        }
        self.suggest_inner(word)
    }

    /// Suggestions remain available in the UI after a user rejects auto-correction,
    /// even though the rejected word stays blocked from automatic replacement.
    fn suggest_after_rejection(&self, word: &str) -> Vec<String> {
        self.suggest_inner(word)
    }

    fn suggest_inner(&self, word: &str) -> Vec<String> {
        let lower = word.to_lowercase();
        if lower.chars().count() < 2 {
            return Vec::new();
        }
        let mut out: Vec<&str> = Vec::new();
        if let Some(fixes) = self.typos.get(&lower) {
            out.extend(fixes.iter().map(String::as_str));
        } else if self.known.contains(&lower) {
            out.extend(variant(&lower));
            let longer = self.words.iter().filter(|w| w.len() > lower.len() && w.starts_with(&lower));
            out.extend(longer.map(String::as_str).take(3));
        } else {
            out = self.closest(&lower);
        }
        out.into_iter().take(3).map(|s| match_case(word, s)).collect()
    }

    /// The three likeliest words for something that is not one. Lower scores are
    /// better: how badly it was mistyped, plus a little for how rare the word is.
    fn closest(&self, typed: &str) -> Vec<&str> {
        let t = typed.as_bytes();
        if !typed.is_ascii() || t.len() > MAX_LEN {
            return Vec::new();
        }
        // the number of wrong letters we forgive grows with the length of the word
        let budget = match t.len() {
            0..=3 => 1.0,
            4..=6 => 2.0,
            _ => 3.0,
        };
        let mine = letters(t);
        let mut best: Vec<(f32, &str)> = Vec::new();
        for (rank, word) in self.words.iter().enumerate() {
            let w = word.as_bytes();
            let rarity = 0.15 * ((rank + 1) as f32).ln();
            let mut score = f32::MAX;
            if w.len() > t.len() && w.starts_with(t) {
                score = 0.9 + 0.15 * (w.len() - t.len()) as f32 + rarity;
            }
            let close = w.len() <= MAX_LEN
                && w.len().abs_diff(t.len()) <= budget as usize
                && (mine & !self.masks[rank]).count_ones() <= budget as u32
                && (self.masks[rank] & !mine).count_ones() <= budget as u32;
            if close {
                let mut cost = typo_cost(t, w, budget);
                // letters simply left out, with both ends right, is very common
                let mut rest = w.iter();
                if t[0] == w[0] && t.last() == w.last() && t.iter().all(|c| rest.any(|x| x == c)) {
                    cost *= 0.7;
                }
                if cost <= budget {
                    // people rarely miss the first letter
                    let first = if t[0] != w[0] && !neighbours(t[0], w[0]) { 0.5 } else { 0.0 };
                    // squared, so one slip beats three however common the word
                    let last = if t.last() != w.last() { 0.4 } else { 0.0 };
                    score = score.min(cost * cost.max(1.0) + first + last + rarity);
                }
            }
            if score < f32::MAX && (best.len() < 3 || score < best[2].0) {
                let at = best.partition_point(|b| b.0 <= score);
                best.insert(at, (score, word));
                best.truncate(3);
            }
        }
        best.into_iter().map(|b| b.1).collect()
    }
}

const MAX_LEN: usize = 24;

/// Which letters a word contains, for skipping hopeless candidates quickly.
fn letters(w: &[u8]) -> u32 {
    w.iter().filter(|c| c.is_ascii_lowercase()).fold(0, |m, c| m | 1 << (c - b'a'))
}

/// Whether two keys touch on a QWERTY keyboard.
fn neighbours(a: u8, b: u8) -> bool {
    fn place(c: u8) -> Option<(i32, i32)> {
        const KEYS: [(i32, i32); 26] = {
            let rows: [&[u8]; 3] = [b"qwertyuiop", b"asdfghjkl", b"zxcvbnm"];
            let stagger = [0, 1, 3]; // quarter keys
            let mut table = [(0, 0); 26];
            let mut y = 0;
            while y < 3 {
                let mut x = 0;
                while x < rows[y].len() {
                    table[(rows[y][x] - b'a') as usize] = (x as i32 * 4 + stagger[y], y as i32 * 4);
                    x += 1;
                }
                y += 1;
            }
            table
        };
        c.is_ascii_lowercase().then(|| KEYS[(c - b'a') as usize])
    }
    match (place(a), place(b)) {
        (Some(p), Some(q)) => a != b && (p.0 - q.0).abs() <= 5 && (p.1 - q.1).abs() <= 4,
        _ => false,
    }
}

/// Edit distance in which common slips are cheaper than random differences.
fn typo_cost(typed: &[u8], word: &[u8], budget: f32) -> f32 {
    let vowel = |c| b"aeiou".contains(&c);
    // a letter too many or too few is cheap if it doubles or neighbours the one before
    let gap = |s: &[u8], i: usize| match i.checked_sub(1).map(|p| s[p]) {
        Some(p) if p == s[i] => 0.5,
        Some(p) if neighbours(p, s[i]) => 0.8,
        _ => 1.0,
    };
    let mut d = [[0.0f32; MAX_LEN + 1]; MAX_LEN + 1];
    for i in 1..=typed.len() {
        d[i][0] = d[i - 1][0] + 1.0;
    }
    for j in 1..=word.len() {
        d[0][j] = d[0][j - 1] + 1.0;
    }
    for i in 1..=typed.len() {
        for j in 1..=word.len() {
            let (a, b) = (typed[i - 1], word[j - 1]);
            let swap = if a == b {
                0.0
            } else if neighbours(a, b) {
                0.7
            } else if vowel(a) && vowel(b) {
                0.8
            } else {
                1.0
            };
            let mut v = (d[i - 1][j - 1] + swap)
                .min(d[i - 1][j] + gap(typed, i - 1))
                .min(d[i][j - 1] + gap(word, j - 1));
            if i > 1 && j > 1 && a == word[j - 2] && typed[i - 2] == b {
                v = v.min(d[i - 2][j - 2] + 0.6);
            }
            d[i][j] = v;
        }
        // two rows over budget (a swap can skip one) means there is no way back
        let low = |row: usize| d[row][..=word.len()].iter().fold(f32::MAX, |m, &v| m.min(v));
        if low(i) > budget && low(i - 1) > budget {
            return f32::MAX;
        }
    }
    d[typed.len()][word.len()]
}

/// Deliberately narrow, so that statements rarely get a question mark.
fn is_question(sentence: &str) -> bool {
    // Normalize common contractions before classifying the opening phrase.
    let normalized = sentence.to_lowercase()
        .replace("who's", "who is").replace("what's", "what is")
        .replace("where's", "where is").replace("when's", "when is")
        .replace("why's", "why is").replace("how's", "how is")
        .replace("who're", "who are").replace("what're", "what are");
    let words: Vec<&str> = normalized.split_whitespace().collect();
    if words.is_empty() { return false; }
    let asks = ["who", "what", "why", "how", "where", "when", "which", "whose"];
    let auxiliaries = ["is", "are", "do", "does", "did", "can", "could", "would", "will", "should", "am", "was", "were", "have", "has", "had", "might", "may"];
    let subjects = ["you", "we", "i", "they", "he", "she", "it", "this", "that", "there", "anyone", "someone"];
    // Interrogative word + auxiliary, including embedded question forms such as
    // "what do you mean" and "who is there".
    if words.len() >= 2 && asks.contains(&words[0]) && (auxiliaries.contains(&words[1]) || words[1] == "there") { return true; }
    // Auxiliary-first questions: "Are they coming?", "Can you help?"
    if words.len() >= 2 && auxiliaries.contains(&words[0]) && subjects.contains(&words[1]) { return true; }
    // Common conversational question phrases that omit a conventional auxiliary.
    if words.len() >= 2 && asks.contains(&words[0]) && ["there", "that", "this", "you", "he", "she", "they", "we"].contains(&words[1]) { return true; }
    false
}

fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c == '\''
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(first) => first.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

fn match_case(typed: &str, fix: &str) -> String {
    let letters = typed.chars().filter(|c| c.is_alphabetic()).count();
    if letters > 1 && typed.chars().all(|c| !c.is_lowercase()) {
        fix.to_uppercase()
    } else if typed.starts_with(char::is_uppercase) {
        capitalize(fix)
    } else {
        fix.to_string()
    }
}

#[derive(Clone, Copy)]
pub struct Options {
    pub autocorrect: bool,
    pub punctuation: bool,
    pub double_space_period: bool,
    pub capitalization: bool,
    pub period_on_enter: bool,
    pub fallback: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options { autocorrect: true, punctuation: true, double_space_period: true, capitalization: true, period_on_enter: false, fallback: false }
    }
}

#[derive(Debug, PartialEq)]
pub enum Action {
    /// Let the key through unchanged.
    Pass,
    /// Swallow the key, erase `back` characters, type `text`, then maybe press Enter.
    Replace { back: usize, text: String, enter: bool },
}

fn replace(back: usize, text: String) -> Action {
    Action::Replace { back, text, enter: false }
}

/// What sits just before the cursor, when the app is able to tell us.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Context {
    Start,
    Mid,
    MidWord,
}

pub fn context_of(before: &str) -> Context {
    let clean: String = before.chars().filter(|c| !matches!(c, '\u{FFFC}' | '\u{200B}' | '\u{FEFF}')).collect();
    let trimmed = clean.trim_end();
    let gap = &clean[trimmed.len()..];
    if trimmed.is_empty() || gap.contains(['\n', '\r']) || (!gap.is_empty() && trimmed.ends_with(['.', '!', '?'])) {
        Context::Start
    } else if gap.is_empty() && trimmed.ends_with(|c: char| c.is_alphanumeric() || c == '\'') {
        Context::MidWord
    } else {
        Context::Mid
    }
}

#[derive(Default)]
pub struct Engine {
    pub opts: Options,
    /// Set while it is not yet safe to rewrite anything.
    pub hold: bool,
    /// Suppress automatic replacements in browser address bars.
    pub suppress_autocorrect: bool,
    text: String,  // what was typed since we last knew where the cursor was
    start: bool,   // `text` began at the start of a sentence
    blind: bool,   // the cursor is inside text we do not know
    no_cap: bool,  // the user refused a capital for this word
    auto_cap: Option<char>,
    declined: Option<char>,
    rejected_word: Option<String>, // keep alternatives visible after undoing an automatic correction
    undo: Option<(String, String)>, // automatic correction undo: (shown, original)
    manual_undo: Option<(String, String)>, // accepted suggestion undo: (shown, original word)
    ignored: HashSet<String>,
    cycle: Option<Cycle>,
    rejected_feedback: Option<(String, String)>,
    accepted_feedback: bool,
    correction_feedback: Option<String>,
}

/// Lets the same shortcut step through the other suggestions.
struct Cycle {
    words: Vec<String>, // the suggestions, then what was typed
    at: usize,
    shown: usize, // characters currently on screen, including the space
}

impl Engine {
    /// The cursor may have moved, so forget everything about the text.
    pub fn reset(&mut self) {
        let (opts, ignored) = (self.opts, std::mem::take(&mut self.ignored));
        *self = Engine { opts, ignored, ..Default::default() };
    }

    pub fn context(&mut self, context: Context) {
        // only fills in what we do not already know from the keys
        if !self.text.is_empty() {
            return;
        }
        match context {
            Context::Start => (self.start, self.blind) = (true, false),
            Context::MidWord => self.blind |= !self.start,
            Context::Mid => self.blind = false,
        }
    }

    fn word(&self) -> &str {
        let cut = self.text.trim_end_matches(is_word_char).len();
        &self.text[cut..]
    }

    /// Part of a URL, number, e-mail address and so on.
    fn skip(&self) -> bool {
        let before = &self.text[..self.text.len() - self.word().len()];
        let glued = before.rsplit(char::is_whitespace).next().unwrap_or("");
        self.blind || !glued.chars().all(|c| c == '(' || c == '"')
    }

    pub fn current_word(&self) -> &str {
        if self.skip() { "" } else { self.word() }
    }

    /// A just-finished word that has an apostrophe version to offer.
    fn lingering(&self) -> Option<&str> {
        let last = self.text.strip_suffix(' ')?.rsplit(' ').next()?;
        variant(last).map(|_| last)
    }

    pub fn suggestions(&self, dict: &Dictionary) -> Vec<String> {
        match self.lingering() {
            Some(last) if !self.blind => variant(last).map(|v| match_case(last, v)).into_iter().collect(),
            _ => match self.rejected_word.as_deref() {
                Some(word) => dict.suggest_after_rejection(word),
                None => dict.suggest(self.current_word()),
            },
        }
    }

    /// Would a word typed after the current one's predecessor begin a sentence?
    fn sentence_start(&self) -> bool {
        let before = &self.text[..self.text.len() - self.word().len()];
        let t = before.trim_end_matches([' ', '(', '"']);
        if t.is_empty() {
            return self.start;
        }
        if t.ends_with(['!', '?']) {
            return before[t.len()..].contains(' ');
        }
        let Some(t2) = t.strip_suffix('.') else { return t.ends_with('\n') };
        let last = t2.rsplit(char::is_whitespace).next().unwrap_or("");
        let abbrev = last.contains('.') && !last.contains('/')
            && last.split('.').all(|p| p.len() <= 1)
            || (last.len() == 1 && last != "I" && last.chars().all(char::is_alphabetic))
            || ["etc", "vs", "mr", "mrs", "dr"].contains(&last.to_lowercase().as_str());
        !abbrev && before[t.len()..].contains(' ')
    }

    fn corrected(&self, dict: &Dictionary, delim: Option<char>) -> String {
        let w = self.word();
        if self.hold || self.suppress_autocorrect || self.skip() || w.is_empty() {
            return w.to_string();
        }
        let mut out = w.to_string();
        let short_acronym = w.len() <= 3 && w.len() > 1 && w.chars().all(char::is_uppercase);
        if self.opts.autocorrect && !short_acronym && !self.ignored.contains(&w.to_lowercase()) {
            if let Some(f) = dict.fix(w) {
                out = match_case(w, f);
            } else if self.opts.fallback && matches!(delim, None | Some(' ' | ',' | '!' | '?')) {
                // not after "." or ":", which may be part of an address
                let plain = w.chars().skip(1).all(char::is_lowercase)
                    && (w.starts_with(char::is_lowercase) || self.sentence_start());
                if let Some(g) = dict.guess(w).filter(|_| plain) {
                    out = g;
                }
            }
        }
        if self.opts.capitalization && !self.no_cap {
            let lone_i = out == "i" || out.starts_with("i'");
            // "i.e." must stay lower case
            if (lone_i && delim != Some('.')) || (!lone_i && self.sentence_start()) {
                // leave names such as "iPhone" alone
                if !out.chars().skip(1).any(char::is_uppercase) {
                    out = capitalize(&out);
                }
            }
        }
        out
    }

    /// What pressing space would turn the current word into, if anything.
    pub fn preview(&self, dict: &Dictionary) -> Option<String> {
        let new = self.corrected(dict, Some(' '));
        (new != self.word()).then_some(new)
    }

    /// Replaces the last `back` characters of our copy of the text.
    fn edit(&mut self, back: usize, new: &str) {
        for _ in 0..back {
            self.text.pop();
        }
        self.text.push_str(new);
        if self.text.len() > 400 {
            let mut cut = 200;
            while !self.text.is_char_boundary(cut) {
                cut += 1;
            }
            self.text.drain(..cut);
            self.start = false;
        }
    }

    pub fn on_char(&mut self, c: char, dict: &Dictionary) -> Action {
        self.rejected_word = None;
        self.manual_undo = None;
        let just_corrected = self.undo.take().is_some();
        self.accepted_feedback = false;
        self.correction_feedback = None;
        self.auto_cap = None;
        self.cycle = None;
        let declined = self.declined.take();
        if is_word_char(c) {
            let first = self.word().is_empty();
            self.text.push(c);
            if first && declined == Some(c) {
                self.no_cap = true;
            } else if first && c.is_lowercase() && self.opts.capitalization && !self.hold && !self.suppress_autocorrect && !self.skip() && self.sentence_start() {
                // capitalise right away, like a phone keyboard
                let upper: String = c.to_uppercase().collect();
                self.edit(1, &upper);
                self.auto_cap = Some(c);
                return replace(0, upper);
            }
            return Action::Pass;
        }

        let after_word = self.text.strip_suffix(' ').is_some_and(|t| t.ends_with(|c: char| c.is_alphanumeric() || c == ')' || c == '"'));
        if c == ' ' && after_word && !self.hold && !self.suppress_autocorrect && !self.blind && just_corrected {
            // A second space confirms the correction that was just applied.
            self.edit(1, " ");
            self.accepted_feedback = true;
            return replace(1, " ".into());
        }
        if c == ' ' && after_word && self.opts.double_space_period && !self.hold && !self.suppress_autocorrect && !self.blind {
            self.edit(1, ". ");
            return replace(1, ". ".into());
        }

        let typed = self.word().to_string();
        let fixed = if ".,!?;:)\" ".contains(c) { self.corrected(dict, Some(c)) } else { typed.clone() };
        let changed = fixed != typed;
        if changed {
            self.edit(typed.chars().count(), &fixed);
        }
        self.text.push(c);
        if c == ' ' {
            self.blind = false;
        }
        self.no_cap = false;
        if !changed {
            return Action::Pass;
        }
        let text = format!("{fixed}{c}");
        self.undo = Some((text.clone(), format!("{typed}{c}")));
        self.correction_feedback = Some(typed.clone());
        replace(typed.chars().count(), text)
    }

    /// `newline` is Shift+Enter, which does not send the message.
    pub fn on_enter(&mut self, dict: &Dictionary, newline: bool) -> Action {
        let typed = self.word().to_string();
        let mut new = self.corrected(dict, None);
        let mut back = typed.chars().count();
        let sentence = self.text.rsplit(['.', '!', '?']).next().unwrap_or("");
        let mark = if is_question(sentence) { '?' } else { '.' };
        let wanted = self.opts.punctuation && self.opts.period_on_enter && !newline && !self.hold && !self.suppress_autocorrect
            && sentence.split_whitespace().count() > 1;
        if wanted && !typed.is_empty() && !self.skip() {
            new.push(mark);
        } else if wanted && typed.is_empty() {
            // the message ends in a space: put the period before it
            let t = self.text.strip_suffix(' ').unwrap_or("");
            let last = t.rsplit(' ').next().unwrap_or("");
            if t.ends_with(char::is_alphanumeric) && !last.contains(['/', '@']) {
                (back, new) = (1, mark.to_string());
            }
        }
        let changed = !self.hold && (back != typed.chars().count() || new != typed);
        let corrected_output: String = new.chars().take_while(|c| is_word_char(*c)).collect();
        let corrected_word = (changed && !typed.is_empty() && corrected_output != typed).then(|| typed.clone());
        self.reset();
        self.correction_feedback = corrected_word;
        self.start = true;
        if changed {
            Action::Replace { back, text: new, enter: true }
        } else {
            Action::Pass
        }
    }

    pub fn on_backspace(&mut self) -> Action {
        self.cycle = None;
        self.rejected_word = None;
        self.rejected_feedback = None;
        self.declined = self.auto_cap.take();
        if let Some((shown, original)) = self.undo.take() {
            if !self.hold {
                let word = original.trim_end_matches(|c| !is_word_char(c)).to_lowercase();
                self.ignored.insert(word.clone());
                let replacement = shown.trim_end_matches(|c: char| !is_word_char(c)).to_lowercase();
                self.rejected_feedback = Some((word.clone(), replacement));
                self.rejected_word = Some(word);
                self.edit(shown.chars().count(), &original);
                return replace(shown.chars().count(), original);
            }
        }
        // A single Backspace immediately after a manual suggestion acceptance
        // reopens the word as it was before that choice. This lets the user
        // reconsider the suggestion without having to reconstruct the original.
        if let Some((shown, original)) = self.manual_undo.take() {
            if !self.hold {
                self.edit(shown.chars().count(), &original);
                self.undo = None;
                self.rejected_word = None;
                return replace(shown.chars().count(), original);
            }
        }
        if self.text.pop().is_none() {
            // deleting text we never saw
            (self.start, self.blind) = (false, true);
        }
        Action::Pass
    }

    /// Returns the correction rejected by the latest Backspace, if any.
    pub fn take_rejected_feedback(&mut self) -> Option<(String, String)> { self.rejected_feedback.take() }
    pub fn take_accepted_feedback(&mut self) -> bool { std::mem::take(&mut self.accepted_feedback) }
    pub fn take_correction_feedback(&mut self) -> Option<String> { self.correction_feedback.take() }

    /// Uses suggestion `i` and remembers the rest.
    pub fn pick(&mut self, list: &[String], i: usize) -> Action {
        let typed = self.lingering().unwrap_or(self.current_word()).to_string();
        let Some(word) = list.get(i) else { return Action::Pass };
        let action = self.accept(word);
        if let Action::Replace { text, .. } = &action {
            let mut words = list.to_vec();
            words.push(typed);
            self.cycle = Some(Cycle { words, at: i, shown: text.chars().count() });
        }
        action
    }

    /// Swaps the word just picked for the next one. Returns its position too.
    pub fn pick_next(&mut self, to: Option<usize>) -> Option<(Action, usize)> {
        if self.hold {
            return None;
        }
        let mut cycle = self.cycle.take()?;
        cycle.at = to.unwrap_or(cycle.at + 1) % cycle.words.len();
        let new = format!("{} ", cycle.words[cycle.at]);
        let back = std::mem::replace(&mut cycle.shown, new.chars().count());
        self.edit(back, &new);
        let at = cycle.at;
        self.cycle = Some(cycle);
        Some((replace(back, new), at))
    }

    /// The user picked a suggestion.
    pub fn accept(&mut self, suggestion: &str) -> Action {
        if self.hold {
            return Action::Pass;
        }
        let mut new = suggestion.to_string();
        let (back, original) = if let Some(last) = self.lingering() {
            (last.chars().count() + 1, last.to_string())
        } else {
            if self.opts.capitalization && self.sentence_start() {
                new = capitalize(&new);
            }
            (self.current_word().chars().count(), self.current_word().to_string())
        };
        if back == 0 {
            return Action::Pass;
        }
        new.push(' ');
        self.edit(back, &new);
        self.manual_undo = Some((new.clone(), original));
        (self.undo, self.auto_cap, self.no_cap) = (None, None, false);
        replace(back, new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dict() -> Dictionary {
        Dictionary::new("<pre>abandonned->abandoned\nbuisness-&gt;business\naccension->accession, ascension\nnot a line</pre>", "the\nhello\nhelp\nworld")
            .with_language("", "here\nwhen\nhome\nget\nhow\nare\nyou\nsee\nyes\nam\nthis\nsay\nnow\ncat\nexample")
    }

    /// Simulates a text box receiving the keys. `<` is Backspace, `\n` is Enter.
    fn typing(e: &mut Engine, keys: &str) -> String {
        let d = dict();
        let mut screen = String::new();
        for k in keys.chars() {
            let action = match k {
                '<' => e.on_backspace(),
                '\n' => e.on_enter(&d, false),
                c => e.on_char(c, &d),
            };
            match action {
                Action::Pass if k == '<' => {
                    screen.pop();
                }
                Action::Pass if k == '\n' => screen.push(k),
                Action::Pass => screen.push(k),
                Action::Replace { back, text, enter } => {
                    for _ in 0..back {
                        screen.pop();
                    }
                    screen.push_str(&text);
                    if enter {
                        screen.push('\n');
                    }
                }
            }
        }
        screen
    }

    fn run(keys: &str) -> String {
        let mut engine = Engine::default();
        engine.opts.fallback = true; // legacy assertions below exercise the optional fallback path
        typing(&mut engine, keys)
    }

    #[test]
    fn dictionary_trailing_spaces_do_not_create_double_spacing() {
        let d = Dictionary::new("buisness -> business \nphrase->two words \n", "");
        assert_eq!(d.fix("buisness"), Some("business"));
        assert_eq!(d.fix("phrase"), Some("two words"));

        let mut e = Engine::default();
        for c in "buisness".chars() {
            assert_eq!(e.on_char(c, &d), Action::Pass);
        }
        assert_eq!(
            e.on_char(' ', &d),
            replace("buisness".chars().count(), "business ".into())
        );
    }

    #[test]
    fn rejected_corrections_are_reported_for_persistent_learning() {
        let mut e = Engine::default();
        let d = dict();
        e.on_char('t', &d); e.on_char('e', &d); e.on_char('h', &d);
        assert!(matches!(e.on_char(' ', &d), Action::Replace { .. }));
        assert!(matches!(e.on_backspace(), Action::Replace { .. }));
        assert_eq!(e.take_rejected_feedback(), Some(("teh".into(), "the".into())));
    }

    #[test]
    fn personal_words_and_rejected_fixes_change_suggestions() {
        let d = dict().with_profile(vec!["Native Auto Correct".to_string()], vec!["teh->the".to_string()]);
        assert_eq!(d.suggest("teh"), ["the"]);
        assert!(d.fix("teh").is_none());
        assert!(d.suggest("Native Auto Correct").is_empty());
    }

    #[test]
    fn rejected_word_keeps_alternatives_visible() {
        let mut e = Engine::default();
        let d = dict();
        for c in "teh ".chars() { e.on_char(c, &d); }
        assert!(matches!(e.on_backspace(), Action::Replace { .. }));
        assert_eq!(e.suggestions(&d), ["the"]);
        e.on_char('x', &d);
        assert!(e.suggestions(&d).is_empty());
    }

    #[test]
    fn double_space_confirms_a_just_applied_correction() {
        let mut e = Engine::default();
        let d = dict();
        e.on_char('t', &d); e.on_char('e', &d); e.on_char('h', &d);
        assert!(matches!(e.on_char(' ', &d), Action::Replace { .. }));
        assert!(matches!(e.on_char(' ', &d), Action::Replace { .. }));
        assert!(e.take_accepted_feedback());
    }

    #[test]
    fn corrects_and_keeps_case() {
        assert_eq!(run("abandonned Buisness BUISNESS "), "abandoned Business BUSINESS ");
        assert_eq!(run("accension "), "accession "); // unsure: first suggestion
    }

    #[test]
    fn capitalises_sentences_and_i() {
        assert_eq!(run("\nhello. world i am here! yes "), "\nHello. World I am here! Yes ");
        assert_eq!(run("i.e. this "), "i.e. this ");
        // deleting an automatic capital and retyping keeps it small
        assert_eq!(run("\ni<iPhone "), "\niPhone ");
    }

    #[test]
    fn double_space_makes_a_period() {
        assert_eq!(run("hello  world "), "hello. World ");
        assert_eq!(run("hello,  "), "hello,  ");
    }

    #[test]
    fn leaves_urls_and_addresses_alone() {
        assert_eq!(run("see example.teh now "), "see example.teh now ");
        assert_eq!(run("me@teh.com "), "me@teh.com ");
    }

    #[test]
    fn address_bar_mode_suppresses_all_automatic_edits() {
        let d = dict();
        let mut e = Engine::default();
        e.suppress_autocorrect = true;
        for ch in "teh  example.com".chars() {
            assert_eq!(e.on_char(ch, &d), Action::Pass);
        }
        assert_eq!(e.on_enter(&d, false), Action::Pass);
    }

    #[test]
    fn backspace_undoes_once_and_is_remembered() {
        let mut e = Engine::default();
        assert_eq!(typing(&mut e, "teh <"), "teh ");
        assert_eq!(typing(&mut e, "teh "), "teh ");
    }

    #[test]
    fn enter_fixes_before_sending() {
        assert_eq!(run("say teh\n"), "say the\n");
        let mut e = Engine::default();
        e.opts.period_on_enter = true;
        assert_eq!(typing(&mut e, "hi teh\n"), "hi the.\n");
    }

    #[test]
    fn does_not_guess_after_losing_track() {
        assert_eq!(run("<teh "), "teh ");
    }

    #[test]
    fn empty_box_capitalises_first_word() {
        let mut e = Engine::default();
        e.context(Context::Start);
        assert_eq!(typing(&mut e, "te"), "Te");
        e.context(Context::MidWord); // already typing: must change nothing
        assert_eq!(typing(&mut e, "h "), "The ");
    }

    #[test]
    fn recognizes_conversational_questions() {
        for phrase in ["Who's there", "What do you mean", "Where are you going", "Can you help", "Are they on the way"] {
            assert!(is_question(phrase), "should recognize: {phrase}");
        }
        assert!(!is_question("I know what you mean"));
    }

    #[test]
    fn suggestions() {
        let d = dict();
        assert_eq!(d.suggest("hel"), ["help", "hello"]);
        assert_eq!(d.suggest("wrold"), ["world"]);
        assert_eq!(d.suggest("Accension"), ["Accession", "Ascension"]);
        let mut e = Engine::default();
        typing(&mut e, "hel");
        assert_eq!(e.accept("hello"), replace(3, "hello ".into()));
    }

    #[test]
    fn backspace_keeps_its_place() {
        assert_eq!(run("\nhi. x<< yes "), "\nHi. Yes ");
        // the undone correction stays undone
        assert_eq!(run("\nok teh <<<<<teh "), "\nOk teh ");
    }

    #[test]
    fn reads_the_text_before_the_cursor() {
        assert_eq!(context_of(""), Context::Start);
        assert_eq!(context_of("ok. "), Context::Start);
        assert_eq!(context_of("ok, "), Context::Mid);
        assert_eq!(context_of("hel"), Context::MidWord);
    }

    #[test]
    fn period_when_sending() {
        let mut e = Engine::default();
        e.opts.period_on_enter = true;
        assert_eq!(typing(&mut e, "see you \n"), "see you.\n");
        assert_eq!(typing(&mut e, "yes\n"), "Yes\n");
        assert_eq!(typing(&mut e, "how are you\n"), "How are you?\n");
        assert_eq!(typing(&mut e, "when i get home\n"), "When I get home.\n");
    }

    #[test]
    fn falls_back_to_the_top_suggestion() {
        assert_eq!(run("a wrold "), "a world ");
        assert_eq!(run("see Wrold "), "see Wrold "); // probably a name
        assert_eq!(run("wrold.com "), "wrold.com ");
        assert_eq!(run("a wrold <"), "a wrold ");
    }

    #[test]
    fn contractions_and_real_words() {
        let d = Dictionary::new("", include_str!("../words.txt"))
            .with_language(include_str!("../contractions.txt"), include_str!("../dictionary.txt"));
        for (typed, fixed) in [("youre", "you're"), ("im", "I'm"), ("whatre", "what're"), ("shouldnt", "shouldn't")] {
            assert_eq!(d.fix(typed), Some(fixed));
        }
        for real in ["its", "were", "well", "ill", "cat", "running", "hello", "lol"] {
            assert_eq!(d.fix(real).map(String::from).or_else(|| d.guess(real)), None, "{real}");
        }
        assert_eq!(d.guess("becaus").as_deref(), Some("because"));
    }

    fn full() -> Dictionary {
        Dictionary::new("", include_str!("../words.txt"))
            .with_language(include_str!("../contractions.txt"), include_str!("../dictionary.txt"))
    }

    #[test]
    fn badly_mistyped_words() {
        let d = full();
        let cases = [
            ("thinhg", "thing"), ("compyter", "computer"), ("keybaord", "keyboard"), ("tommorow", "tomorrow"),
            ("intrestng", "interesting"), ("beautfl", "beautiful"), ("rwmwmber", "remember"), ("becuase", "because"),
            ("gpnna", "gonna"), ("lmaoo", "lmao"), ("messge", "message"), ("probaly", "probably"),
        ];
        let start = std::time::Instant::now();
        let got: Vec<_> = cases.iter().map(|c| (c.0, d.suggest(c.0))).collect();
        println!("{got:?}\n{:?} per word", start.elapsed() / cases.len() as u32);
        let missed: Vec<_> = cases.iter().zip(&got).filter(|(c, g)| g.1.first().map(String::as_str) != Some(c.1)).collect();
        assert!(missed.is_empty(), "{missed:?}");
    }

    #[test]
    fn curated_typing_typos_cover_mechanical_and_spelling_patterns() {
        let d = full();
        for (typed, fixed) in [
            ("comming", "coming"), ("definately", "definitely"), ("freind", "friend"),
            ("thsi", "this"), ("buisness", "business"), ("tommorow", "tomorrow"),
            ("accomodate", "accommodate"), ("becuase", "because"), ("realy", "really"),
        ] {
            assert_eq!(d.fix(typed), Some(fixed), "{typed}");
        }
    }

    #[test]
    fn slang_is_left_alone() {
        let d = full();
        for w in SLANG.split_whitespace() {
            assert!(d.fix(w).is_none(), "slang must never be auto-replaced: {w}");
            assert!(d.guess(w).is_none(), "slang must not trigger unknown-word fallback: {w}");
        }
    }

    #[test]
    fn apostrophe_versions_are_offered_not_forced() {
        let d = full();
        let mut e = Engine::default();
        for c in "its ".chars() {
            assert_eq!(e.on_char(c, &d), Action::Pass);
        }
        assert_eq!(e.suggestions(&d), ["it's"]);
        assert_eq!(e.accept("it's"), replace(4, "it's ".into()));
    }

    #[test]
    fn manual_suggestion_backspace_restores_original_for_reselection() {
        let mut e = Engine::default();
        let d = dict();
        for c in "Whole".chars() { assert_eq!(e.on_char(c, &d), Action::Pass); }

        let first = e.accept("Wholesome");
        assert_eq!(first, replace(5, "Wholesome ".into()));
        assert_eq!(e.on_backspace(), replace(10, "Whole".into()));
        assert_eq!(e.current_word(), "Whole");

        // A second choice is based on the restored word, not the previous fix.
        assert_eq!(e.accept("Wholesale"), replace(5, "Wholesale ".into()));
        assert_eq!(e.on_backspace(), replace(10, "Whole".into()));
        assert_eq!(e.accept("Wholehearted"), replace(5, "Wholehearted ".into()));
    }

    #[test]
    fn typing_after_manual_acceptance_cancels_reconsideration_undo() {
        let mut e = Engine::default();
        let d = dict();
        for c in "Whole".chars() { e.on_char(c, &d); }
        assert_eq!(e.accept("Wholesome"), replace(5, "Wholesome ".into()));
        // Once the user continues typing, Backspace is an ordinary character edit,
        // not a request to roll back the earlier suggestion.
        assert_eq!(e.on_char('x', &d), Action::Pass);
        assert_eq!(e.on_backspace(), Action::Pass);
        assert_eq!(e.text, "Wholesome ");
    }

    #[test]
    fn picking_again_steps_through_and_back_to_what_was_typed() {
        let mut e = Engine::default();
        typing(&mut e, "hel");
        let list = vec!["help".to_string(), "hello".to_string()];
        assert_eq!(e.pick(&list, 0), replace(3, "help ".into()));
        assert_eq!(e.pick_next(None), Some((replace(5, "hello ".into()), 1)));
        assert_eq!(e.pick_next(None), Some((replace(6, "hel ".into()), 2)));
        assert_eq!(e.pick_next(None), Some((replace(4, "help ".into()), 0)));
        typing(&mut e, "a");
        assert_eq!(e.pick_next(None), None);
    }
}
