// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Platform/SystemLanguages.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// macOS `AppleLanguages` becomes the POSIX locale environment.

/// The user's languages, most preferred first: gettext's `LANGUAGE` list, then the first of
/// `LC_ALL`, `LC_MESSAGES` and `LANG`. Entries stay in POSIX form (`fr_CA.UTF-8`), which
/// [`crate::keyword_languages`] reads.
pub fn preferred_languages() -> Vec<String> {
    let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let locale = var("LC_ALL").or_else(|| var("LC_MESSAGES")).or_else(|| var("LANG"));
    let is_c = |v: &str| matches!(v.split(['.', '@']).next(), Some("C" | "POSIX"));
    let mut result: Vec<String> = Vec::new();
    // gettext ignores LANGUAGE under the C locale.
    if locale.as_deref().is_none_or(|l| !is_c(l))
        && let Some(list) = var("LANGUAGE")
    {
        result.extend(list.split(':').filter(|l| !l.is_empty() && !is_c(l)).map(str::to_owned));
    }
    if let Some(locale) = locale.filter(|l| !is_c(l))
        && !result.contains(&locale)
    {
        result.push(locale);
    }
    result
}
