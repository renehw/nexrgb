//! Interface languages: English, Brazilian Portuguese and Spanish.
//!
//! The current language is global, so the engine thread and the tray can read it too.
//! Every visible string is written in all three languages at its definition: `Text` for
//! constant tables, `tr` for plain strings and `trf!` for formatted ones. An error that is kept
//! and shown later is a `Message`, which is written in the language current when it is shown.

use serde::{Deserialize, Deserializer, Serialize};
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    En,
    Pt,
    Es,
}

impl Lang {
    pub const ALL: [Lang; 3] = [Lang::En, Lang::Pt, Lang::Es];

    /// Returns the language's own name, the same in every interface language.
    pub fn name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Pt => "Português (Brasil)",
            Lang::Es => "Español",
        }
    }

    /// Maps a locale tag such as `pt_BR.UTF-8`, `pt-BR` or `es-419` to a language.
    ///
    /// Only the language subtag counts, so `est` is not Spanish. English, `C` and `POSIX` (the
    /// system's "no language") mean English. Any other language gives `None`.
    pub fn from_tag(tag: &str) -> Option<Lang> {
        let lang = tag
            .split(['_', '-', '.', '@', ':'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match lang.as_str() {
            "pt" => Some(Lang::Pt),
            "es" => Some(Lang::Es),
            "en" | "c" | "posix" => Some(Lang::En),
            _ => None,
        }
    }

    /// Picks the language from locale tags in order of preference.
    ///
    /// The first tag that is a supported language wins and tags of other languages are skipped;
    /// with none, the result is English.
    pub fn from_tags<S: AsRef<str>>(tags: impl IntoIterator<Item = S>) -> Lang {
        tags.into_iter()
            .find_map(|t| Lang::from_tag(t.as_ref()))
            .unwrap_or(Lang::En)
    }
}

/// Returns the language the system asks for, read once.
pub fn system() -> Lang {
    static SYSTEM: OnceLock<Lang> = OnceLock::new();
    *SYSTEM.get_or_init(|| Lang::from_tags(sys_locale::get_locales()))
}

/// Reads the saved choice from a project file.
///
/// A missing, null, unknown or malformed value means "follow the system", and never makes the
/// whole file fail to load.
pub fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Lang>, D::Error> {
    let v = Option::<serde_json::Value>::deserialize(d)?;
    Ok(v.and_then(|v| serde_json::from_value(v).ok()))
}

#[cfg(not(test))]
mod state {
    use super::Lang;
    use std::sync::atomic::{AtomicU8, Ordering};

    static CURRENT: AtomicU8 = AtomicU8::new(0);

    pub fn get() -> Lang {
        Lang::ALL[CURRENT.load(Ordering::Relaxed) as usize % Lang::ALL.len()]
    }

    pub fn put(l: Lang) {
        CURRENT.store(
            Lang::ALL.iter().position(|x| *x == l).unwrap_or(0) as u8,
            Ordering::Relaxed,
        );
    }
}

/// Tests run in parallel, so each thread gets its own language (English by default).
#[cfg(test)]
mod state {
    use super::Lang;
    use std::cell::Cell;

    thread_local! {
        static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
    }

    pub fn get() -> Lang {
        CURRENT.with(Cell::get)
    }

    pub fn put(l: Lang) {
        CURRENT.with(|c| c.set(l));
    }
}

pub fn current() -> Lang {
    state::get()
}

/// Sets the current language; `None` follows the system language.
pub fn set(choice: Option<Lang>) {
    state::put(choice.unwrap_or_else(system));
}

/// One string in the three languages, for constant tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    en: &'static str,
    pt: &'static str,
    es: &'static str,
}

impl Text {
    pub const fn new(en: &'static str, pt: &'static str, es: &'static str) -> Self {
        Self { en, pt, es }
    }

    pub fn get(&self) -> &'static str {
        self.in_lang(current())
    }

    pub fn in_lang(&self, l: Lang) -> &'static str {
        match l {
            Lang::En => self.en,
            Lang::Pt => self.pt,
            Lang::Es => self.es,
        }
    }
}

/// An error text that is only turned into words when it is shown, so that it follows a language
/// change made while it is on screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Our own text, written in the language current at the time.
    Text(Text),
    /// A message that came from the system, which stays as it was given. There is deliberately no
    /// `From<String>`: a string built with `trf!` would then convert silently and stay frozen in
    /// the language it was made in, so a system text must be wrapped by hand, as `System(..)`.
    System(String),
}

impl std::fmt::Display for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Message::Text(t) => f.write_str(t.get()),
            Message::System(s) => f.write_str(s),
        }
    }
}

impl From<Text> for Message {
    fn from(t: Text) -> Self {
        Message::Text(t)
    }
}

impl From<std::io::Error> for Message {
    fn from(e: std::io::Error) -> Self {
        Message::System(e.to_string())
    }
}

/// Returns a plain string in the current language.
pub fn tr(en: &'static str, pt: &'static str, es: &'static str) -> &'static str {
    Text::new(en, pt, es).get()
}

/// Formats a string in the current language, with one `format!` per language so that a missing
/// translation does not compile.
///
/// Usage: `trf!("en {x}", "pt {x}", "es {x}", x = 1)`.
macro_rules! trf {
    ($en:literal, $pt:literal, $es:literal $(, $($arg:tt)*)?) => {
        match $crate::i18n::current() {
            $crate::i18n::Lang::En => format!($en $(, $($arg)*)?),
            $crate::i18n::Lang::Pt => format!($pt $(, $($arg)*)?),
            $crate::i18n::Lang::Es => format!($es $(, $($arg)*)?),
        }
    };
}
pub(crate) use trf;

/// The button that connects to the lights. Texts that quote it use this, so they stay in step.
pub const CONNECT: Text = Text::new(
    "Connect to the lights",
    "Conectar às luzes",
    "Conectar a las luces",
);

/// The beginning of the "connect on open" checkbox, which other texts quote.
pub const AUTO_CONNECT: Text = Text::new(
    "Connect automatically",
    "Conectar sozinho",
    "Conectar automáticamente",
);

/// The number-of-LEDs-on-a-connector field, which other texts quote.
pub const LEDS_ON: Text = Text::new("Connected LEDs", "LEDs ligados", "LED conectados");

/// Returns the count with its noun, such as `1 LED` or `5 LEDs`.
///
/// Spanish writes LED the same in the plural.
pub fn leds(n: usize) -> String {
    if n == 1 || current() == Lang::Es {
        format!("{n} LED")
    } else {
        format!("{n} LEDs")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_tags() {
        let l = Lang::from_tag;
        for t in ["pt", "pt_BR.UTF-8", "pt-BR", "PT_br", "pt_PT@euro", "pt:en"] {
            assert_eq!(l(t), Some(Lang::Pt), "{t}");
        }
        for t in ["es", "es-419", "es_ES.UTF-8", "ES-mx", "es_AR"] {
            assert_eq!(l(t), Some(Lang::Es), "{t}");
        }
        for t in ["en", "en_US.UTF-8", "en-GB", "C", "C.UTF-8", "POSIX"] {
            assert_eq!(l(t), Some(Lang::En), "{t}");
        }
        for t in ["est", "est_EE", "pta", "fr_FR", "gl", "", "_"] {
            assert_eq!(l(t), None, "{t}");
        }
    }

    #[test]
    fn the_first_supported_preference_wins() {
        use Lang::*;
        let cases: [(&[&str], Lang); 8] = [
            (&["gl", "es"], Es),
            (&["ca-ES", "es-ES"], Es),
            (&["fr", "pt-BR"], Pt),
            (&["C", "es_ES"], En),
            (&["en-US", "pt-BR"], En),
            (&["est", "pt"], Pt),
            (&[], En),
            (&["fr"], En),
        ];
        for (tags, want) in cases {
            assert_eq!(Lang::from_tags(tags.iter().copied()), want, "{tags:?}");
        }
    }

    #[test]
    fn a_message_is_written_when_it_is_shown() {
        const T: Text = Text::new("one", "um", "uno");
        let own = Message::from(T);
        let system = Message::System("denied".into());
        set(Some(Lang::Pt));
        assert_eq!(own.to_string(), "um");
        set(Some(Lang::Es));
        assert_eq!(own.to_string(), "uno");
        assert_eq!(system.to_string(), "denied");
        let io = Message::from(std::io::Error::other("boom"));
        assert_eq!(io, Message::System("boom".into()));
        set(Some(Lang::En));
    }

    #[test]
    fn names_and_serialized_values() {
        for (l, name, code) in [
            (Lang::En, "English", "\"en\""),
            (Lang::Pt, "Português (Brasil)", "\"pt\""),
            (Lang::Es, "Español", "\"es\""),
        ] {
            assert_eq!(l.name(), name);
            assert_eq!(serde_json::to_string(&l).unwrap(), code);
            assert_eq!(serde_json::from_str::<Lang>(code).unwrap(), l);
        }
    }

    #[test]
    fn the_language_is_per_thread_in_tests() {
        set(Some(Lang::Es));
        assert_eq!(tr("a", "b", "c"), "c");
        std::thread::spawn(|| assert_eq!(current(), Lang::En))
            .join()
            .unwrap();
        set(Some(Lang::Pt));
        assert_eq!(trf!("{}!", "{}?", "{}.", 1), "1?");
        let x = 7;
        assert_eq!(trf!("n={x}", "n={x}", "n={x}"), "n=7");
        assert_eq!(Text::new("a", "b", "c").get(), "b");
        assert_eq!(Text::new("a", "b", "c").in_lang(Lang::En), "a");
        set(Some(Lang::En));
    }

    #[test]
    fn counts_with_their_noun() {
        assert_eq!(leds(0), "0 LEDs");
        assert_eq!(leds(1), "1 LED");
        assert_eq!(leds(2), "2 LEDs");
        set(Some(Lang::Es));
        assert_eq!(leds(2), "2 LED");
        set(Some(Lang::En));
    }
}
