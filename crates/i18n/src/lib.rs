//! UI language: the English text is the key, a missing German entry falls back to English.

use std::sync::atomic::{AtomicU8, Ordering};

mod de;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Lang {
    #[default]
    En,
    De,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::De];

    /// Name in its own language, for the picker.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::De => "Deutsch",
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code)
    }
}

// A global: free functions and worker threads have no `App` to ask.
static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(lang: Lang) {
    LANG.store(lang as u8, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    match LANG.load(Ordering::Relaxed) {
        1 => Lang::De,
        _ => Lang::En,
    }
}

/// Translates `en` into the current language.
pub fn tr(en: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::De => de::TABLE
            .binary_search_by_key(&en, |(k, _)| k)
            .map_or(en, |i| de::TABLE[i].1),
    }
}

/// Like [`tr`] for text that is not a literal; unknown text (user data) comes back unchanged.
pub fn tr_str(en: &str) -> &str {
    match lang() {
        Lang::En => en,
        Lang::De => de::TABLE
            .binary_search_by_key(&en, |(k, _)| k)
            .map_or(en, |i| de::TABLE[i].1),
    }
}

/// Translates a template and replaces each `{name}` with its value.
pub fn tr_args(en: &'static str, args: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut s = tr(en).to_string();
    for (name, value) in args {
        s = s.replace(&format!("{{{name}}}"), &value.to_string());
    }
    s
}

/// `tr_fmt!("Imported {n} rows", n = rows)`
#[macro_export]
macro_rules! tr_fmt {
    ($en:literal $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::tr_args($en, &[$((stringify!($name), &$value as &dyn ::std::fmt::Display)),*])
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_and_unique() {
        assert!(de::TABLE.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn placeholders_match() {
        for (en, de) in de::TABLE {
            fn names(s: &str) -> Vec<&str> {
                let mut v: Vec<_> = s
                    .split('{')
                    .skip(1)
                    .filter_map(|p| p.split('}').next())
                    .collect();
                v.sort();
                v
            }
            assert_eq!(names(en), names(de), "{en}");
        }
    }

    #[test]
    fn translates_and_falls_back() {
        set_lang(Lang::De);
        assert_eq!(tr("File"), "Datei");
        assert_eq!(tr("no such text"), "no such text");
        assert_eq!(tr_fmt!("{n} rows", n = 3), "3 Zeilen");
        set_lang(Lang::En);
        assert_eq!(tr("File"), "File");
        assert_eq!(tr_fmt!("{n} rows", n = 3), "3 rows");
    }
}
