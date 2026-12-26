//! Language of the interface (Spanish or English), shared by the SDL window and
//! the Android app.
//!
//! Both texts go together where they are used: `tr("Sí", "Yes")` and, with
//! values, `trf!("Nivel {}", "Level {}", n)`. There are no translation files
//! that could fall behind.

use std::sync::atomic::{AtomicBool, Ordering};

/// Languages of the interface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Es,
    En,
}

/// Player's preference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// The system's.
    #[default]
    Auto,
    Es,
    En,
}

impl Choice {
    pub const ALL: [Choice; 3] = [Choice::Auto, Choice::Es, Choice::En];

    /// Name in the preferences file.
    pub fn id(self) -> &'static str {
        match self {
            Choice::Auto => "auto",
            Choice::Es => "es",
            Choice::En => "en",
        }
    }

    pub fn from_id(s: &str) -> Option<Choice> {
        Choice::ALL.into_iter().find(|c| c.id() == s)
    }

    /// Language that corresponds to this preference.
    pub fn resolve(self) -> Lang {
        match self {
            Choice::Auto => detect(),
            Choice::Es => Lang::Es,
            Choice::En => Lang::En,
        }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

/// Changes the language of the texts.
pub fn set(l: Lang) {
    ENGLISH.store(l == Lang::En, Ordering::Relaxed);
}

/// Is it in English?
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

/// The text in the current language.
pub fn tr(es: &'static str, en: &'static str) -> &'static str {
    if english() {
        en
    } else {
        es
    }
}

/// Like [`tr`], with values (`format!`).
#[macro_export]
macro_rules! trf {
    ($es:literal, $en:literal $(, $a:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $a)*) } else { format!($es $(, $a)*) }
    };
}

/// Language of a locale code (`es_ES.UTF-8`, `en-US`): Spanish for the
/// languages of Spain and Latin America, English for the rest.
pub fn from_locale(code: &str) -> Option<Lang> {
    let c = code.trim().to_ascii_lowercase();
    let l: &str = c.split(['_', '-', '.', '@']).next().unwrap_or("");
    match l {
        "" | "c" | "posix" => None,
        "es" | "ca" | "gl" | "eu" | "ast" => Some(Lang::Es),
        _ => Some(Lang::En),
    }
}

/// System language (locale environment variables; on Windows, where they do not
/// exist, the frontend sets it). Without data, English.
pub fn detect() -> Lang {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|v| std::env::var(v).ok())
        .find(|v| !v.trim().is_empty())
        .and_then(|v| from_locale(&v))
        .unwrap_or(Lang::En)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locales() {
        assert_eq!(from_locale("es_ES.UTF-8"), Some(Lang::Es));
        assert_eq!(from_locale("es-419"), Some(Lang::Es));
        assert_eq!(from_locale("en_US"), Some(Lang::En));
        assert_eq!(from_locale("fr_FR.UTF-8"), Some(Lang::En));
        assert_eq!(from_locale("C.UTF-8"), None);
        assert_eq!(from_locale(""), None);
        for c in Choice::ALL {
            assert_eq!(Choice::from_id(c.id()), Some(c));
        }
    }
}
