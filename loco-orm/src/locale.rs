//! Locale switching for validation and error messages (D1039, Rails `I18n.with_locale`).
//!
//! A [`Messages`] is one locale's catalogue; [`Locales`] holds several, each under its tag
//! (`"en"`, `"es"`, `"pt-BR"`), with an optional parent tag to fall back to (`I18n::Backend::Fallbacks`)
//! and a default locale (`I18n.default_locale`). Nothing is global:
//!
//! * per call: [`Locales::in_locale`] returns the tag's catalogue (parent chain attached), and
//!   [`Locales::translate`] and friends take the tag as an argument;
//! * per scope: [`with_locale`] runs a future with a locale set (a task-local, so it follows the
//!   task across `.await` points and never leaks to another task), and [`with_locale_sync`] does
//!   the same for plain code. [`Locales::current`] reads it, falling back to the default locale.
//!
//! An unknown tag is [`UnknownLocale`] (Rails `I18n::InvalidLocale`), never a silent fallback to
//! the default.

use std::fmt;

use crate::error::ValidationErrors;
use crate::messages::Messages;
use crate::model::Model;

tokio::task_local! {
    static LOCALE: String;
}

/// A locale tag no catalogue was registered under.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownLocale(pub String);

impl fmt::Display for UnknownLocale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?} is not a registered locale", self.0)
    }
}

impl std::error::Error for UnknownLocale {}

/// Run `fut` with `tag` as the current locale (`I18n.with_locale(tag) { .. }`). The previous
/// locale is back when it finishes; a nested call shadows the outer one.
pub async fn with_locale<F: Future>(tag: impl Into<String>, fut: F) -> F::Output {
    LOCALE.scope(tag.into(), fut).await
}

/// [`with_locale`] for code that does not `.await`.
pub fn with_locale_sync<R>(tag: impl Into<String>, f: impl FnOnce() -> R) -> R {
    LOCALE.sync_scope(tag.into(), f)
}

/// The tag set by the innermost [`with_locale`], if any.
#[must_use]
pub fn scoped_locale() -> Option<String> {
    LOCALE.try_with(Clone::clone).ok()
}

#[derive(Clone, Debug)]
struct Entry {
    tag: String,
    messages: Messages,
    parent: Option<String>,
}

/// The catalogues of every locale an application speaks; see the module docs.
#[derive(Clone, Debug)]
pub struct Locales {
    entries: Vec<Entry>,
    default: String,
}

impl Default for Locales {
    /// One `en` locale with the built-in messages, the default.
    fn default() -> Self {
        Self::new().locale("en", Messages::new())
    }
}

impl Locales {
    /// No locales and `en` as the default tag; add some with [`Locales::locale`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            default: "en".to_owned(),
        }
    }

    /// Register (or replace) the catalogue of `tag`.
    #[must_use]
    pub fn locale(mut self, tag: impl Into<String>, messages: Messages) -> Self {
        let tag = tag.into();
        if let Some(entry) = self.entries.iter_mut().find(|e| e.tag == tag) {
            entry.messages = messages;
        } else {
            self.entries.push(Entry {
                tag,
                messages,
                parent: None,
            });
        }
        self
    }

    /// `tag` asks `parent` for a message it has no entry for (`es-MX` falls back to `es`). A
    /// parent cycle is cut where it closes.
    #[must_use]
    pub fn fallback(mut self, tag: &str, parent: impl Into<String>) -> Self {
        if let Some(entry) = self.entries.iter_mut().find(|e| e.tag == tag) {
            entry.parent = Some(parent.into());
        }
        self
    }

    /// `I18n.default_locale = tag`: what [`Locales::current`] reads outside any [`with_locale`].
    #[must_use]
    pub fn default_locale(mut self, tag: impl Into<String>) -> Self {
        self.default = tag.into();
        self
    }

    /// The registered tags, in registration order.
    #[must_use]
    pub fn tags(&self) -> Vec<&str> {
        self.entries.iter().map(|e| e.tag.as_str()).collect()
    }

    /// Whether `tag` has a catalogue (`I18n.locale_available?`).
    #[must_use]
    pub fn available(&self, tag: &str) -> bool {
        self.entries.iter().any(|e| e.tag == tag)
    }

    /// The locale in force: the innermost [`with_locale`] tag, else the default.
    #[must_use]
    pub fn current(&self) -> String {
        scoped_locale().unwrap_or_else(|| self.default.clone())
    }

    /// The catalogue of `tag` with its parent locales attached as fallbacks.
    ///
    /// # Errors
    /// [`UnknownLocale`] when `tag` (not a parent further up the chain: a missing parent just ends
    /// the chain) has no catalogue.
    pub fn in_locale(&self, tag: &str) -> Result<Messages, UnknownLocale> {
        let mut seen = vec![tag];
        let mut chain = Vec::new();
        let mut next = Some(tag);
        while let Some(t) = next {
            let Some(entry) = self.entries.iter().find(|e| e.tag == t) else {
                if chain.is_empty() {
                    return Err(UnknownLocale(tag.to_owned()));
                }
                break;
            };
            chain.push(&entry.messages);
            next = entry.parent.as_deref().filter(|p| !seen.contains(p));
            if let Some(p) = next {
                seen.push(p);
            }
        }
        let mut out = chain[chain.len() - 1].clone();
        for m in chain[..chain.len() - 1].iter().rev() {
            out = (*m).clone().fallback(out);
        }
        Ok(out)
    }

    /// The catalogue of the locale in force ([`Locales::current`]).
    ///
    /// # Errors
    /// [`UnknownLocale`] when the scoped or default tag has no catalogue.
    pub fn current_messages(&self) -> Result<Messages, UnknownLocale> {
        self.in_locale(&self.current())
    }

    /// [`Messages::translate`] in the locale in force.
    ///
    /// # Errors
    /// [`UnknownLocale`] as [`Locales::current_messages`].
    pub fn translate<M: Model>(
        &self,
        errors: &ValidationErrors,
    ) -> Result<ValidationErrors, UnknownLocale> {
        Ok(self.current_messages()?.translate::<M>(errors))
    }

    /// [`Messages::translate`] in `tag`, whatever the locale in force.
    ///
    /// # Errors
    /// [`UnknownLocale`] when `tag` has no catalogue.
    pub fn translate_in<M: Model>(
        &self,
        tag: &str,
        errors: &ValidationErrors,
    ) -> Result<ValidationErrors, UnknownLocale> {
        Ok(self.in_locale(tag)?.translate::<M>(errors))
    }

    /// [`Messages::record_invalid_message`] in the locale in force.
    ///
    /// # Errors
    /// [`UnknownLocale`] as [`Locales::current_messages`].
    pub fn record_invalid_message(
        &self,
        errors: &ValidationErrors,
    ) -> Result<String, UnknownLocale> {
        Ok(self.current_messages()?.record_invalid_message(errors))
    }
}
