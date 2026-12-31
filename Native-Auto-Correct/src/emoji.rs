//! Small offline keyword-to-emoji suggestions.
const EMOJI: &[(&str, &[&str])] = &[
    ("heart", &["❤️", "💖", "💗"]), ("love", &["❤️", "🥰", "😍"]),
    ("smile", &["😊", "🙂", "😄"]), ("happy", &["😊", "😃", "🥳"]),
    ("laugh", &["😂", "🤣", "😆"]), ("lol", &["😂", "🤣"]),
    ("sad", &["😢", "😭", "☹️"]), ("cry", &["😭", "😢"]),
    ("wink", &["😉", "😜"]), ("cool", &["😎", "🆒"]),
    ("fire", &["🔥", "❤️‍🔥"]), ("thumbsup", &["👍", "👍🏻", "👍🏽"]),
    ("thanks", &["🙏", "💐"]), ("pray", &["🙏", "🛐"]),
    ("check", &["✅", "☑️"]), ("done", &["✅", "🎉"]),
    ("star", &["⭐", "🌟", "✨"]), ("party", &["🥳", "🎉", "🎊"]),
    ("rocket", &["🚀", "🛸"]), ("coffee", &["☕", "🫖"]),
    ("thinking", &["🤔", "🧐"]), ("eyes", &["👀", "🧐"]),
    ("100", &["💯"]), ("ok", &["👌", "👍", "✅"]),
];

pub fn suggestions(word: &str) -> Vec<String> {
    let key = word.trim().trim_matches(':').to_lowercase();
    EMOJI.iter().find(|(name, _)| *name == key)
        .map(|(_, values)| values.iter().map(|s| (*s).to_string()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emoji_lookup_is_offline_and_case_insensitive() {
        assert_eq!(suggestions("Heart")[0], "❤️");
        assert_eq!(suggestions(":fire:")[0], "🔥");
        assert!(suggestions("not-an-emoji").is_empty());
    }
}
