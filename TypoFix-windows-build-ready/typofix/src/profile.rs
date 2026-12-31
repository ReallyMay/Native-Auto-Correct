//! Persistent per-user vocabulary, correction feedback, backups, and statistics.
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub corrections: u64,
    pub rejected: u64,
    pub accepted: u64,
    pub emoji_picks: u64,
}

#[derive(Clone, Debug)]
pub struct Profile {
    dir: PathBuf,
    pub personal_words: BTreeSet<String>,
    pub rejected_pairs: Vec<(String, String)>,
    pub stats: Stats,
    pub corrected_words: BTreeMap<String, u64>,
}

impl Profile {
    pub fn open(dir: impl Into<PathBuf>) -> Self {
        let dir = dir.into();
        let _ = fs::create_dir_all(&dir);
        let personal_words = read_lines(&dir.join("personal_words.txt"))
            .into_iter().filter(|w| valid_word(w)).collect();
        let rejected_pairs = read_lines(&dir.join("rejected.txt"))
            .into_iter().filter_map(|line| line.split_once("->").map(|(a,b)| (a.to_string(), b.to_string())))
            .collect();
        let stats = read_stats(&dir.join("stats.tsv"));
        let corrected_words = read_word_counts(&dir.join("corrected_words.tsv"));
        Self { dir, personal_words, rejected_pairs, stats, corrected_words }
    }

    pub fn add_word(&mut self, word: &str) -> io::Result<bool> {
        let word = word.trim();
        if !valid_word(word) { return Ok(false); }
        let changed = self.personal_words.insert(word.to_lowercase());
        if changed { self.save_words()?; }
        Ok(changed)
    }

    pub fn remove_word(&mut self, word: &str) -> io::Result<bool> {
        let changed = self.personal_words.remove(&word.trim().to_lowercase());
        if changed { self.save_words()?; }
        Ok(changed)
    }

    pub fn import_words(&mut self, path: &Path) -> io::Result<usize> {
        let text = fs::read_to_string(path)?;
        let before = self.personal_words.len();
        for line in text.lines() {
            let word = line.trim();
            if !word.is_empty() && !word.starts_with('#') && valid_word(word) {
                self.personal_words.insert(word.to_lowercase());
            }
        }
        self.save_words()?;
        Ok(self.personal_words.len() - before)
    }

    pub fn export_words(&self, path: &Path) -> io::Result<()> {
        atomic_write(path, &self.personal_words.iter().cloned().collect::<Vec<_>>().join("\n"))
    }

    pub fn record_rejection(&mut self, original: &str, replacement: &str) {
        let pair = (original.to_lowercase(), replacement.to_lowercase());
        if pair.0.is_empty() || pair.0 == pair.1 { return; }
        if !self.rejected_pairs.contains(&pair) { self.rejected_pairs.push(pair); }
        self.stats.rejected = self.stats.rejected.saturating_add(1);
        let body = self.rejected_pairs.iter().map(|(a,b)| format!("{a}->{b}")).collect::<Vec<_>>().join("\n");
        let _ = atomic_write(&self.dir.join("rejected.txt"), &body);
        self.save_stats();
    }

    pub fn record_correction(&mut self, accepted: bool) {
        self.stats.corrections = self.stats.corrections.saturating_add(1);
        if accepted { self.stats.accepted = self.stats.accepted.saturating_add(1); }
        self.save_stats();
    }

    pub fn record_word_correction(&mut self, word: &str) {
        let word = word.trim().to_lowercase();
        if word.is_empty() || !valid_word(&word) { return; }
        let count = self.corrected_words.entry(word).or_insert(0);
        *count = count.saturating_add(1);
        self.save_word_counts();
    }

    fn save_word_counts(&self) {
        let body = self.corrected_words.iter()
            .map(|(word, count)| format!("{word}\t{count}"))
            .collect::<Vec<_>>().join("\n");
        let _ = atomic_write(&self.dir.join("corrected_words.tsv"), &body);
    }

    pub fn record_emoji(&mut self) {
        self.stats.emoji_picks = self.stats.emoji_picks.saturating_add(1);
        self.save_stats();
    }

    pub fn rejected_text(&self) -> String {
        self.rejected_pairs.iter().map(|(a,b)| format!("{a}->{b}")).collect::<Vec<_>>().join("\n")
    }

    pub fn backup_to(&self, destination: &Path) -> io::Result<()> {
        fs::create_dir_all(destination)?;
        for name in ["settings.ini", "personal.txt", "personal_words.txt", "excluded_apps.txt", "rejected.txt", "stats.tsv", "corrected_words.tsv"] {
            let src = self.dir.join(name);
            if src.exists() { fs::copy(src, destination.join(name))?; }
        }
        Ok(())
    }

    pub fn restore_from(&mut self, source: &Path) -> io::Result<()> {
        for name in ["settings.ini", "personal.txt", "personal_words.txt", "excluded_apps.txt", "rejected.txt", "stats.tsv", "corrected_words.tsv"] {
            let src = source.join(name);
            if src.is_file() { fs::copy(src, self.dir.join(name))?; }
        }
        *self = Self::open(self.dir.clone());
        Ok(())
    }

    fn save_words(&self) -> io::Result<()> {
        atomic_write(&self.dir.join("personal_words.txt"), &self.personal_words.iter().cloned().collect::<Vec<_>>().join("\n"))
    }

    fn save_stats(&self) {
        let s = self.stats;
        let body = format!("corrections\t{}\nrejected\t{}\naccepted\t{}\nemoji_picks\t{}\n", s.corrections, s.rejected, s.accepted, s.emoji_picks);
        let _ = atomic_write(&self.dir.join("stats.tsv"), &body);
    }
}

fn valid_word(word: &str) -> bool {
    !word.is_empty() && word.chars().count() <= 64 && word.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '-')
}

fn read_lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path).unwrap_or_default().lines().map(str::trim)
        .filter(|s| !s.is_empty() && !s.starts_with('#')).map(str::to_string).collect()
}

fn read_word_counts(path: &Path) -> BTreeMap<String, u64> {
    read_lines(path).into_iter().filter_map(|line| {
        let (word, count) = line.split_once('\t')?;
        let word = word.trim().to_lowercase();
        let count = count.parse::<u64>().ok()?;
        (valid_word(&word) && count > 0).then_some((word, count))
    }).collect()
}

fn read_stats(path: &Path) -> Stats {
    let mut s = Stats::default();
    for line in read_lines(path) {
        if let Some((key, value)) = line.split_once('\t') {
            let n = value.parse().unwrap_or(0);
            match key { "corrections" => s.corrections = n, "rejected" => s.rejected = n,
                "accepted" => s.accepted = n, "emoji_picks" => s.emoji_picks = n, _ => {} }
        }
    }
    s
}

/// Per-user Native Auto Correct data directory.
pub fn data_dir() -> PathBuf {
    {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
    let current = base.join("Native Auto Correct");
    let legacy = base.join("TypoFix");
    // Keep existing settings, dictionaries, and diagnostics when upgrading.
    if !current.exists() && legacy.exists() {
        let _ = fs::rename(&legacy, &current);
    }
    current
}
}

fn atomic_write(path: &Path, body: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() { fs::create_dir_all(parent)?; }
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, body)?;
    if path.exists() { fs::remove_file(path)?; }
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!("native_auto_correct-profile-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()))
    }

    #[test]
    fn personal_words_round_trip_and_backup_restore() {
        let dir = temp();
        let mut p = Profile::open(&dir);
        assert!(p.add_word("Native Auto Correct").unwrap());
        assert!(!p.add_word("bad word").unwrap());
        let backup = dir.with_extension("backup");
        p.backup_to(&backup).unwrap();
        p.remove_word("native_auto_correct").unwrap();
        p.restore_from(&backup).unwrap();
        assert!(p.personal_words.contains("native_auto_correct"));
        let _ = fs::remove_dir_all(dir);
        let _ = fs::remove_dir_all(backup);
    }

    #[test]
    fn per_word_correction_counts_persist_and_restore() {
        let dir = temp();
        let mut profile = Profile::open(&dir);
        profile.record_word_correction("teh");
        profile.record_word_correction("teh");
        profile.record_word_correction("recieve");
        assert_eq!(Profile::open(&dir).corrected_words.get("teh"), Some(&2));
        let backup = dir.with_extension("word-count-backup");
        profile.backup_to(&backup).unwrap();
        let mut restored = Profile::open(dir.with_extension("restored"));
        restored.restore_from(&backup).unwrap();
        assert_eq!(restored.corrected_words.get("teh"), Some(&2));
        assert_eq!(restored.corrected_words.get("recieve"), Some(&1));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(backup);
        let _ = fs::remove_dir_all(dir.with_extension("restored"));
    }

    #[test]
    fn feedback_and_stats_are_persistent() {
        let dir = temp();
        let mut p = Profile::open(&dir);
        p.record_rejection("teh", "the");
        p.record_correction(true);
        let again = Profile::open(&dir);
        assert_eq!(again.rejected_pairs, vec![("teh".into(), "the".into())]);
        assert_eq!(again.stats.accepted, 1);
        let _ = fs::remove_dir_all(dir);
    }
}
