//! The language the settings' names and help are shown in, and plugins are told
//! (`language.shown`): English or Chinese, the system's when not set. What is written in the
//! settings file stays as it is in every language: `font.size = 14`.

use serde::{Deserialize, Serialize};

/// The language the settings say.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// The system's: Chinese when it is set to Chinese, else English.
    #[default]
    System,
    En,
    Zh,
}

/// `[language]`.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default, deny_unknown_fields)]
pub struct LanguageConfig {
    /// What the settings' names and help are shown in.
    pub shown: Language,
}

/// The words a person reads: in English, or in Chinese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    English,
    Chinese,
}

impl Language {
    /// The language named as the settings file writes it: `system`, `en`, `zh`.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "system" => Some(Self::System),
            "en" => Some(Self::En),
            "zh" => Some(Self::Zh),
            _ => None,
        }
    }

    /// The words to show, with `system` the words the system's language gives.
    #[must_use]
    pub const fn words_with(self, system: Words) -> Words {
        match self {
            Self::En => Words::English,
            Self::Zh => Words::Chinese,
            Self::System => system,
        }
    }

    /// The language plugins are told, as `zh-CN` (`docs/plan-plugins.md`): the system's when
    /// not set; when chosen, the system's still if it is of the chosen language (`zh-TW` for
    /// `zh`), else the chosen one's (`zh-CN`, `en`).
    #[must_use]
    pub fn tag(self) -> String {
        self.tag_with(&system_tag())
    }

    /// [`Language::tag`], the system's language being `system` (as [`system_tag`] gives it).
    #[must_use]
    pub fn tag_with(self, system: &str) -> String {
        let of = |primary: &str, otherwise: &str| {
            let same = system.split('-').next().is_some_and(|first| first.eq_ignore_ascii_case(primary));
            if same { system.to_owned() } else { otherwise.to_owned() }
        };
        match self {
            Self::System => system.to_owned(),
            Self::En => of("en", "en"),
            Self::Zh => of("zh", "zh-CN"),
        }
    }
}

/// The system's language as `zh-CN`: a Unix `LANG`'s `zh_CN.UTF-8` read so too; `en` when the
/// system says none, or something unreadable.
#[must_use]
pub fn system_tag() -> String {
    tag_of(sys_locale::get_locale())
}

fn tag_of(system: Option<String>) -> String {
    let tag = system.unwrap_or_default();
    let tag = tag.split(['.', '@']).next().unwrap_or_default().replace('_', "-");
    let fine =
        !tag.is_empty() && tag != "C" && tag != "POSIX" && tag.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if fine { tag } else { "en".to_owned() }
}

impl Words {
    /// The words the system's language gives: asked of the system.
    #[must_use]
    pub fn system() -> Self {
        Self::of_locale(sys_locale::get_locale().as_deref())
    }

    /// The words the language `locale` gives, as a system names it (`zh-CN`, `zh_TW.UTF-8`,
    /// `en-US`): Chinese for Chinese, English for any other or none.
    #[must_use]
    pub fn of_locale(locale: Option<&str>) -> Self {
        let chinese = locale.is_some_and(|name| name.get(..2).is_some_and(|two| two.eq_ignore_ascii_case("zh")));
        if chinese { Self::Chinese } else { Self::English }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_s_language_is_chinese_only_when_it_is_named_so() {
        for chinese in ["zh-CN", "zh_TW.UTF-8", "ZH-Hans", "zh"] {
            assert_eq!(Words::of_locale(Some(chinese)), Words::Chinese, "{chinese}");
        }
        for other in ["en-US", "C", "POSIX", "z", "", "ja-JP", "中文"] {
            assert_eq!(Words::of_locale(Some(other)), Words::English, "{other}");
        }
        assert_eq!(Words::of_locale(None), Words::English, "no language said: English");
        for system in [Words::English, Words::Chinese] {
            assert_eq!(Language::System.words_with(system), system, "not set: the system's");
            assert_eq!(Language::Zh.words_with(system), Words::Chinese, "chosen: whatever the system says");
            assert_eq!(Language::En.words_with(system), Words::English);
        }
    }

    #[test]
    fn the_system_s_language_is_read_as_a_tag() {
        assert_eq!(tag_of(Some("zh-CN".into())), "zh-CN");
        assert_eq!(tag_of(Some("zh_CN.UTF-8".into())), "zh-CN", "a Unix LANG");
        assert_eq!(tag_of(Some("de_DE@euro".into())), "de-DE");
        assert_eq!(tag_of(Some("C".into())), "en", "no language");
        assert_eq!(tag_of(Some("POSIX".into())), "en");
        assert_eq!(tag_of(None), "en");
        assert_eq!(tag_of(Some("x y\n".into())), "en", "nothing unreadable passed on");
        assert_eq!(system_tag(), tag_of(sys_locale::get_locale()), "the system's, not a fixed one");
    }

    #[test]
    fn plugins_are_told_the_chosen_language_keeping_the_system_s_kind_of_it() {
        for system in ["zh-CN", "zh-TW", "en-GB", "de-DE", "en"] {
            assert_eq!(Language::System.tag_with(system), system, "not set: the system's");
        }
        assert_eq!(Language::Zh.tag_with("zh-TW"), "zh-TW", "the system's Chinese");
        assert_eq!(Language::Zh.tag_with("ZH-hk"), "ZH-hk");
        assert_eq!(Language::Zh.tag_with("en-US"), "zh-CN");
        assert_eq!(Language::Zh.tag_with("zhx"), "zh-CN", "only the whole first part");
        assert_eq!(Language::En.tag_with("en-GB"), "en-GB");
        assert_eq!(Language::En.tag_with("zh-CN"), "en");
        assert_eq!(Language::En.tag_with("de-DE"), "en");
    }

    #[test]
    fn a_language_is_named_as_the_file_writes_it() {
        for language in [Language::System, Language::En, Language::Zh] {
            let written = toml::Value::try_from(language).expect("written");
            assert_eq!(Language::named(written.as_str().expect("a word")), Some(language));
        }
        assert_eq!(Language::named("chinese"), None);
    }
}
