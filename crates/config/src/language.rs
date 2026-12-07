//! The language the settings' names and help are shown in (`language.shown`): English or
//! Chinese, the system's when not set. What is written in the settings file stays as it is in
//! every language: `font.size = 14`.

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
    fn a_language_is_named_as_the_file_writes_it() {
        for language in [Language::System, Language::En, Language::Zh] {
            let written = toml::Value::try_from(language).expect("written");
            assert_eq!(Language::named(written.as_str().expect("a word")), Some(language));
        }
        assert_eq!(Language::named("chinese"), None);
    }
}
