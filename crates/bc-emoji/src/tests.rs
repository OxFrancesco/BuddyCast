// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tests/EmojiTests.swift` and `Tests/EmojiSearchTests.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28:
// the harness checks become Rust tests; POSIX locale names join the language cases.

use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use crate::model::data;
use crate::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("bc-emoji-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf { self.0.join(name) }
}

impl Drop for TempDir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn catalog() -> Vec<EmojiEntry> { parse(data::RAW, &[]) }

fn glyphs<'a>(results: &[&'a EmojiEntry]) -> Vec<&'a str> { results.iter().map(|e| e.glyph.as_str()).collect() }

fn at(seconds: u64) -> std::time::SystemTime { UNIX_EPOCH + Duration::from_secs(seconds) }

// EmojiTests.swift

#[test]
fn dataset_is_complete() {
    let entries = catalog();
    assert!(entries.len() > 1900, "dataset has {} records (want > 1900)", entries.len());
    let unique: std::collections::HashSet<_> = entries.iter().map(|e| &e.glyph).collect();
    assert_eq!(unique.len(), entries.len(), "glyphs are unique");
    let categories: std::collections::HashSet<_> = entries.iter().map(|e| e.category).collect();
    assert_eq!(categories.len(), EmojiCategory::ALL.len(), "every category is populated");

    let find = |glyph: &str| entries.iter().find(|e| e.glyph == glyph);
    let wave = entries.iter().find(|e| e.name == "waving hand").unwrap();
    assert!(wave.supports_skin_tone, "👋 is tone-capable");
    assert!(wave.keywords.contains("hello"), "👋 carries CLDR keywords");
    assert!(!find("🧑‍🤝‍🧑").unwrap().supports_skin_tone, "multi-person ZWJ is not tone-capable");
    assert_eq!(find("€").unwrap().category, EmojiCategory::Currency, "€ landed in Currency");
    assert_eq!(find("※").unwrap().category, EmojiCategory::Cjk, "※ landed in CJK Symbols");
    assert_eq!(find("⌘").unwrap().category, EmojiCategory::KeysAndTechnical, "⌘ landed in Keys & Technical");
    assert!(find("\u{F8FF}").unwrap().keywords.contains("apple"), "U+F8FF is searchable as apple");
}

#[test]
fn categories_and_filters() {
    assert!(EmojiCategory::ALL.iter().all(|c| !c.system_image().is_empty()), "every category has a menu symbol");
    let filters = EmojiCategoryFilter::all_cases();
    assert_eq!(filters.len(), EmojiCategory::ALL.len() + 3, "all, pinned and frequent precede every catalog category");
    assert_eq!(filters[0], EmojiCategoryFilter::All, "All Categories is the default row");
    assert_eq!(EmojiCategory::Symbols.item_title(), "Symbol", "symbol categories use Symbol actions");
    assert_eq!(EmojiCategory::Flags.item_title(), "Emoji", "emoji categories use Emoji actions");
}

#[test]
fn grid_density_is_bounded() {
    use EmojiGridZoom::*;
    let c = EmojiGridColumns::ALL.map(|c| c.count());
    assert_eq!(c, [6, 7, 8, 9, 10], "grid densities cover six through ten columns");
    assert_eq!(EmojiGridColumns::DEFAULT, EmojiGridColumns::EIGHT, "the default grid has eight columns");
    let eight = EmojiGridColumns::EIGHT;
    assert_eq!(EmojiGridColumns::SIX.applying(ZoomIn, eight), None, "zoom-in stops at six");
    assert_eq!(EmojiGridColumns::TEN.applying(ZoomOut, eight), None, "zoom-out stops at ten");
    assert_eq!(eight.applying(ZoomIn, eight), Some(EmojiGridColumns::SEVEN), "zoom-in drops one");
    assert_eq!(eight.applying(ZoomOut, eight), Some(EmojiGridColumns::NINE), "zoom-out adds one");
    assert_eq!(
        EmojiGridColumns::SIX.applying(ActualSize, EmojiGridColumns::NINE),
        Some(EmojiGridColumns::NINE),
        "actual size returns to the configured default"
    );
    assert_eq!(
        EmojiGridColumns::NINE.applying(ActualSize, EmojiGridColumns::NINE),
        None,
        "actual size at the default changes nothing"
    );
}

#[test]
fn keyword_packs_append_after_english() {
    let merged = parse("A|alpha|ob|0|red\nB|beta|ob|0|", &["A|rouge,vif\nbad line\nB|bleu", "A|rot"]);
    let keywords: Vec<&str> = merged.iter().map(|e| e.keywords.as_str()).collect();
    assert_eq!(keywords, ["red,rouge,vif,rot", "bleu"], "packs append keywords");
}

#[test]
fn keyword_packs_are_well_formed_and_reachable() {
    let available = available_languages();
    let mut sorted = available.clone();
    sorted.sort();
    assert_eq!(sorted, ["de", "es", "fr", "ja", "ko", "pt", "ru", "zh-Hans"], "keyword packs ship for the supported languages");
    let entries = catalog();
    let glyphs: std::collections::HashSet<&str> = entries.iter().map(|e| e.glyph.as_str()).collect();
    for (name, pack) in data::KEYWORD_PACKS {
        let lines: Vec<&str> = pack.split('\n').filter(|l| !l.is_empty()).collect();
        assert!(lines.len() > 1500, "{name} pack has {} lines", lines.len());
        for line in &lines {
            let fields: Vec<&str> = line.split('|').collect();
            assert!(
                fields.len() == 2 && glyphs.contains(fields[0]) && !fields[1].is_empty(),
                "{name} pack is well-formed and keyed by catalog glyphs: {line}"
            );
        }
        assert_eq!(keyword_languages(&available, &[name]), [name], "{name} pack is reachable by its own language");
    }
}

#[test]
fn preferred_languages_pick_packs() {
    let available = available_languages();
    let cases: [(&[&str], &[&str]); 11] = [
        (&["en-US"], &[]),
        (&["en-GB", "fr-CA"], &["fr"]),
        (&["fr-FR", "de-DE", "fr-CA"], &["fr", "de"]),
        (&["zh-CN"], &["zh-Hans"]),
        (&["zh-Hans-CN", "zh-SG"], &["zh-Hans"]),
        (&["pt-PT"], &["pt"]),
        (&["sr-Latn-RS"], &[]),
        // POSIX locale names, as Linux spells them.
        (&["fr_CA.UTF-8"], &["fr"]),
        (&["zh_CN.UTF-8"], &["zh-Hans"]),
        (&["zh_TW.UTF-8"], &[]),
        (&["C.UTF-8", "de_DE@euro"], &["de"]),
    ];
    for (preferred, expected) in cases {
        assert_eq!(keyword_languages(&available, preferred), expected, "{preferred:?} reads the {expected:?} packs");
    }
}

#[test]
fn skin_tones_apply_to_capable_entries() {
    assert_eq!(apply_tone(EmojiSkinTone::Dark, "👋"), "👋🏿", "modifier appended");
    let entries = catalog();
    let victory = entries.iter().find(|e| e.name == "victory hand").unwrap();
    assert!(victory.glyph.contains('\u{FE0F}'), "✌️ base carries VS16");
    let toned = victory.display(EmojiSkinTone::Light);
    assert!(!toned.contains('\u{FE0F}') && toned.contains('\u{1F3FB}'), "tone strips VS16 and appends the modifier");
    assert_eq!(victory.display(EmojiSkinTone::None), victory.glyph, "tone none leaves the glyph alone");
    let holding_hands = entries.iter().find(|e| e.glyph == "🧑‍🤝‍🧑").unwrap();
    assert_eq!(holding_hands.display(EmojiSkinTone::Dark), holding_hands.glyph, "tone ignored on non-capable entries");
}

// EmojiSearchTests.swift

#[test]
fn pins_keep_authored_order() {
    let dir = TempDir::new("pins");
    let path = dir.file("pinned.json");
    std::fs::write(&path, r#"["A","","A","B"]"#).unwrap();
    let mut pinned = PinnedEmojiStore::open(&path);
    assert_eq!(pinned.glyphs(), ["A", "B"], "pin load drops blanks and duplicates");
    pinned.toggle("C").unwrap();
    assert_eq!(pinned.glyphs(), ["A", "B", "C"], "a new pin is appended");
    pinned.swap("C", "B").unwrap();
    assert_eq!(pinned.glyphs(), ["A", "C", "B"], "a swap exchanges exactly the two named pins");
    pinned.swap("A", "missing").unwrap();
    assert_eq!(pinned.glyphs(), ["A", "C", "B"], "a swap with an unpinned glyph changes nothing");
    pinned.toggle("C").unwrap();
    assert_eq!(pinned.glyphs(), ["A", "B"], "toggling an existing pin removes it");
    pinned.replace(vec!["B".into(), "B".into(), "D".into(), "".into()]).unwrap();
    assert_eq!(pinned.glyphs(), ["B", "D"], "backup replacement preserves sanitized order");
    assert_eq!(PinnedEmojiStore::open(&path).glyphs(), ["B", "D"], "pin order survives a store reload");
    let mut unwritable = PinnedEmojiStore::open(&dir.0);
    assert!(unwritable.toggle("A").is_err(), "pin persistence failures are reported");
}

#[test]
fn queries_find_their_emoji() {
    let dir = TempDir::new("queries");
    let frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let index = EmojiIndex::new::<&str>(&[]);
    for (query, glyph, max_rank) in [
        ("pray", "🙏", 5),
        (":+1:", "👍", 1),
        (":-1:", "👎", 1),
        (":rocket:", "🚀", 1),
        ("hand waving", "👋", 1),
        ("face joy", "😂", 1),
        ("tears joy", "😂", 1),
        ("birthday", "🎂", 1),
        ("party", "🎉", 1),
        ("states united", "🇺🇸", 1),
    ] {
        let results = index.search(query, &frequent, EmojiIndex::DEFAULT_LIMIT);
        assert!(
            glyphs(&results).iter().take(max_rank).any(|g| *g == glyph),
            "{query} finds {glyph} in the first {max_rank} results, got {:?}",
            &glyphs(&results)[..results.len().min(5)]
        );
    }
}

#[test]
fn other_languages_add_keywords_and_keep_english_ranking() {
    let dir = TempDir::new("languages");
    let frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let limit = EmojiIndex::DEFAULT_LIMIT;
    let index = EmojiIndex::new::<&str>(&[]);
    let multilingual = EmojiIndex::new(&["fr-FR", "ja-JP", "en-US"]);
    for (query, glyph) in [
        ("poulet", "🐔"),
        ("gateau", "🎂"),
        ("gâteau d'anniversaire", "🎂"),
        ("allemagne", "🇩🇪"),
        ("ねこ", "🐱"),
        ("ネコ", "🐱"),
        ("寿司", "🍣"),
    ] {
        let results = multilingual.search(query, &frequent, limit);
        assert!(glyphs(&results).iter().take(3).any(|g| *g == glyph), "{query} finds {glyph} in the first 3 results");
    }
    assert!(
        glyphs(&multilingual.search("poulet", &frequent, limit)).contains(&"🍗"),
        "a localized keyword reaches every glyph CLDR files it under"
    );
    for query in ["chicken", "birthday", "party", "pray", "red heart", "hand waving", "cat"] {
        let top5 = |i: &EmojiIndex| {
            i.search(query, &frequent, limit).iter().take(5).map(|e| e.glyph.clone()).collect::<Vec<_>>()
        };
        assert_eq!(top5(&multilingual), top5(&index), "{query} ranks as it does in English alone");
    }
    let english = EmojiIndex::new(&["en-US"]);
    let keywords = |i: &EmojiIndex| i.entries().iter().map(|e| e.keywords.clone()).collect::<Vec<_>>();
    assert_eq!(keywords(&english), keywords(&index), "English reads no pack");

    let chinese = EmojiIndex::new(&["zh-Hans-CN", "en-US"]);
    for (query, glyph) in [("猫", "🐱"), ("汉堡", "🍔"), ("cat", "🐱")] {
        let results = chinese.search(query, &frequent, limit);
        assert!(
            glyphs(&results).iter().take(3).any(|g| *g == glyph),
            "{query} finds {glyph} with Simplified Chinese keywords"
        );
    }
}

#[test]
fn multiword_and_folding_rules() {
    let dir = TempDir::new("multiword");
    let frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let limit = EmojiIndex::DEFAULT_LIMIT;
    let index = EmojiIndex::new::<&str>(&[]);
    let has = |query: &str, glyph: &str| glyphs(&index.search(query, &frequent, limit)).contains(&glyph);
    assert!(has("hand waving", "👋"), "multiword terms can match in either order");
    assert!(!has("and waving", "👋"), "multiword terms must begin a word");
    assert!(!has("hello missing", "👋"), "every multiword term must match");
    assert!(index.search("quuxxyz", &frequent, limit).is_empty(), "unmatched query");
    assert_eq!(
        glyphs(&index.search("  RED\t HEART\n", &frequent, limit)),
        glyphs(&index.search("red heart", &frequent, limit)),
        "case and whitespace do not change ranking"
    );
    let accented = glyphs(&index.search("piñata", &frequent, limit));
    assert!(!accented.is_empty());
    assert_eq!(accented, glyphs(&index.search("ＰＩＮＡＴＡ", &frequent, limit)), "accent and width folding are preserved");

    for (query, glyph) in [
        ("face screaming in fear", "😱"),
        ("leaf fluttering in wind", "🍃"),
        ("family: man boy", "👨‍👦"),
        ("family: man  girl", "👨‍👧"),
        ("couple with heart: woman man", "👩‍❤️‍👨"),
    ] {
        assert_eq!(
            index.search(query, &frequent, limit).first().map(|e| e.glyph.as_str()),
            Some(glyph),
            "full name still ranks first: {query}"
        );
    }
}

#[test]
fn keyword_boundaries_and_tiers() {
    let dir = TempDir::new("boundaries");
    let frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let limit = EmojiIndex::DEFAULT_LIMIT;
    let mut boundaries = EmojiIndex::default();
    boundaries.load::<&str>("A|zebra|ob|0|red,blue\nB|ladybug bug|ob|0|red", &[]);
    let search = |index: &EmojiIndex, q: &str| {
        index.search(q, &frequent, limit).iter().map(|e| e.glyph.clone()).collect::<Vec<_>>()
    };
    assert!(!search(&boundaries, "db").contains(&"A".to_string()), "a fuzzy match cannot cross keyword boundaries");
    assert_eq!(search(&boundaries, "red blue").first().map(String::as_str), Some("A"), "separate query words may match separate keywords");
    assert!(
        !search(&boundaries, "red,blue zebra").contains(&"A".to_string()),
        "one term cannot cross the serialized keyword separator"
    );
    assert_eq!(search(&boundaries, "bug red").first().map(String::as_str), Some("B"), "a later word-start hit survives an earlier mid-word hit");

    boundaries.load::<&str>("A|zebra|ob|0|red blue\nB|blue red|ob|0|\nC|zebra|ob|0|red,blue", &[]);
    assert_eq!(search(&boundaries, "red blue"), ["A", "B", "C"], "a literal phrase outranks reordered name words, then separate keywords");
    assert_eq!(search(&boundaries, "blue red").first().map(String::as_str), Some("B"), "a literal full name outranks metadata matches");

    boundaries.load::<&str>("A|red balloon|ob|0|\nB|zebra|ob|0|red\nC|redwood|ob|0|\nD|red|ob|0|", &[]);
    assert_eq!(
        search(&boundaries, "red"),
        ["D", "A", "B", "C"],
        "full name, complete leading word, exact keyword, then partial leading word"
    );
}

#[test]
fn usage_breaks_ties_never_tiers() {
    let dir = TempDir::new("usage");
    let limit = EmojiIndex::DEFAULT_LIMIT;
    let mut frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let index = EmojiIndex::new::<&str>(&[]);
    frequent.record("🙏").unwrap();
    assert_eq!(index.search("pray", &frequent, limit)[0].glyph, "🙏", "usage reranks a tie");

    let mut ranking = EmojiIndex::default();
    ranking.load::<&str>("A|alpha|ob|0|\nB|beta|ob|0|alpha", &[]);
    let ranking_path = dir.file("ranking-frequency.json");
    let mut ranking_frequency = FrequentEmojiStore::open(&ranking_path);
    ranking_frequency.record("B").unwrap();
    assert_eq!(ranking.search("alpha", &ranking_frequency, limit)[0].glyph, "A", "usage cannot overtake a stronger text match");

    ranking.load::<&str>("A|alpha|ob|0|red\nB|beta|ob|0|red", &[]);
    let records = |store: &FrequentEmojiStore| store.records().iter().map(|r| r.glyph.clone()).collect::<Vec<_>>();
    ranking_frequency
        .replace(vec![FrequentEmoji::new("A", 2, at(100)), FrequentEmoji::new("B", 1, at(200))])
        .unwrap();
    assert_eq!(records(&ranking_frequency), ["B", "A"], "history uses recency, not counts");
    assert_eq!(ranking.search("red", &ranking_frequency, limit)[0].glyph, "A", "count breaks text ties before recency");
    ranking_frequency.record("A").unwrap();
    assert_eq!(records(&ranking_frequency), ["A", "B"], "reusing an emoji moves it to the front");
    assert_eq!(records(&FrequentEmojiStore::open(&ranking_path)), ["A", "B"], "history order survives a reload");
    ranking_frequency
        .replace(vec![FrequentEmoji::new("A", 2, at(100)), FrequentEmoji::new("B", 2, at(200))])
        .unwrap();
    assert_eq!(
        ranking.search("red", &ranking_frequency, limit)[0].glyph,
        "B",
        "recency breaks equal-count ties and replacement invalidates the memo"
    );
    ranking_frequency.replace(vec![]).unwrap();
    assert_eq!(ranking.search("red", &ranking_frequency, limit)[0].glyph, "A", "clearing usage restores catalog order");

    let mut other = FrequentEmojiStore::open(dir.file("other-frequency.json"));
    other.record("B").unwrap();
    assert_eq!(ranking.search("red", &other, limit)[0].glyph, "B", "another frequency store is scored independently");
    assert_eq!(ranking.search("red", &frequent, limit)[0].glyph, "A", "stores with equal revisions cannot share a cached ranking");

    other.replace(vec![FrequentEmoji::new("B", 2, at(200)), FrequentEmoji::new("B", 1, at(100))]).unwrap();
    assert_eq!(ranking.search("red", &other, limit)[0].glyph, "B", "duplicate imported glyphs do not crash search");
    assert!(
        records(&other) == ["B"] && other.records()[0].count == 2,
        "an import keeps only the newest tally of a repeated glyph"
    );
}

#[test]
fn history_is_capped_and_evicts_the_oldest() {
    let dir = TempDir::new("history");
    let mut history = FrequentEmojiStore::open(dir.file("history.json"));
    history.replace((0..300).map(|i| FrequentEmoji::new(i.to_string(), 100, at(i))).collect()).unwrap();
    history.record("new").unwrap();
    assert_eq!(history.records()[0].glyph, "new", "new usage leads a full history");
    assert!(
        history.records().len() == 300 && !history.records().iter().any(|r| r.glyph == "0"),
        "a full history evicts the oldest emoji"
    );
}

#[test]
fn limits_and_empty_queries() {
    let dir = TempDir::new("limits");
    let frequent = FrequentEmojiStore::open(dir.file("frequency.json"));
    let index = EmojiIndex::new::<&str>(&[]);
    assert_eq!(index.search("face", &frequent, 1).len(), 1, "one-result limit");
    assert_eq!(index.search("face", &frequent, 12).len(), 12, "limit is memoized");
    assert!(index.search(" ", &frequent, EmojiIndex::DEFAULT_LIMIT).is_empty(), "empty query");
    assert!(index.search("face", &frequent, 0).is_empty(), "zero limit");
}
