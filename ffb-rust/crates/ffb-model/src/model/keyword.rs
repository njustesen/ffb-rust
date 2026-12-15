use serde::{Deserialize, Serialize};

/// 1:1 translation of com.fumbbl.ffb.model.Keyword.
#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Keyword {
    // team level
    MASTER_CHEF, VAMPIRE_LORD,
    // player level
    ANIMAL, BEASTMAN, BIG_GUY, BLITZER, BLOCKER, BUGMAN, CATCHER,
    CONSTRUCT, DWARF, ELF, GHOUL, GNOBLAR, GNOME, GOBLIN, HALFLING,
    HUMAN, LINEMAN, LIZARDMAN, MINOTAUR, OGRE, ORC, RUNNER, SKAVEN,
    SKELETON, SNAKEMAN, SNOTLING, SPAWN, SPECIAL,
    /// n34 (8385b50d2): known by name from KEYWORDS_SPITE_AND_ZOAT on.
    SPITE,
    SQUIRREL, THRALL,
    THROWER, TREEMAN, TROLL, UNDEAD, VAMPIRE, WEREWOLF, WRAITH, YHETEE,
    /// n34 (8385b50d2): known by name from KEYWORDS_SPITE_AND_ZOAT on.
    ZOAT,
    ZOMBIE,
    // fallback
    ALL, UNKNOWN,
    /// Upstream custom keyword (n302 36ffc0521, §U1.5 CUSTOM_KEYWORDS): any other roster name,
    /// equal to another case-insensitively, kept as a handle into [`CustomKeyword`]'s interner.
    CUSTOM(CustomKeyword),
}

/// A custom (non-official) keyword: upstream `new Keyword(name.trim(), true, true)`. Kept `Copy`
/// by interning: `spelling` is this instance's own spelling (upstream `getName`), `key` Java's
/// `key(name)` (trimmed, lower case) that `equals` / `hashCode` compare.
#[derive(Debug, Clone, Copy)]
pub struct CustomKeyword { spelling: u32, key: u32 }

impl PartialEq for CustomKeyword {
    fn eq(&self, other: &Self) -> bool { self.key == other.key }
}
impl Eq for CustomKeyword {}
impl std::hash::Hash for CustomKeyword {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) { self.key.hash(state) }
}
impl Serialize for CustomKeyword {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.serialize_str(self.name()) }
}
impl<'de> Deserialize<'de> for CustomKeyword {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(CustomKeyword::intern(&String::deserialize(d)?))
    }
}

type Interner = (std::collections::HashMap<String, u32>, Vec<&'static str>);
static CUSTOM_KEYWORDS: std::sync::OnceLock<std::sync::Mutex<Interner>> = std::sync::OnceLock::new();

fn interned(text: &str) -> u32 {
    let cell = CUSTOM_KEYWORDS.get_or_init(|| std::sync::Mutex::new((Default::default(), Vec::new())));
    let mut guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = guard.0.get(text) {
        return *i;
    }
    let i = guard.1.len() as u32;
    guard.1.push(Box::leak(text.to_string().into_boxed_str()));
    guard.0.insert(text.to_string(), i);
    i
}

fn text(i: u32) -> &'static str {
    let cell = CUSTOM_KEYWORDS.get_or_init(|| std::sync::Mutex::new((Default::default(), Vec::new())));
    let guard = cell.lock().unwrap_or_else(|e| e.into_inner());
    guard.1[i as usize]
}

impl CustomKeyword {
    /// Upstream `new Keyword(name, true, true)` for an already trimmed, non-official name.
    pub fn intern(name: &str) -> Self {
        CustomKeyword { spelling: interned(name), key: interned(&name.trim().to_lowercase()) }
    }

    /// Upstream `getName()`: the spelling this keyword was created with.
    pub fn name(self) -> &'static str { text(self.spelling) }

    /// Upstream `key(name)`: trimmed, lower case (the order of custom keywords).
    pub fn key(self) -> &'static str { text(self.key) }

    /// Upstream `getDisplayName()` for a custom keyword: each space-separated word gets its first
    /// letter upper cased, the rest unchanged (empty words kept).
    pub fn display_name(self) -> String {
        self.name().split(' ').map(|w| {
            let mut c = w.chars();
            match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() }
        }).collect::<Vec<_>>().join(" ")
    }
}

/// Upstream `Keyword.forName` (n302) from CUSTOM_KEYWORDS on: `null` / blank -> `None` (UNKNOWN),
/// an official name (trimmed, any case) -> `Err(trimmed)` for the caller's official lookup,
/// anything else -> a custom keyword.
pub fn custom_keyword_for_name(name: &str, official: impl Fn(&str) -> bool) -> Option<Result<CustomKeyword, String>> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }
    if official(trimmed) {
        return Some(Err(trimmed.to_string()));
    }
    Some(Ok(CustomKeyword::intern(trimmed)))
}

impl Keyword {
    pub fn get_name(self) -> &'static str {
        match self {
            Keyword::CUSTOM(c) => c.name(),
            Keyword::MASTER_CHEF => "Master Chef",
            Keyword::VAMPIRE_LORD => "Vampire Lord",
            Keyword::ANIMAL => "Animal",
            Keyword::BEASTMAN => "Beastman",
            Keyword::BIG_GUY => "Big Guy",
            Keyword::BLITZER => "Blitzer",
            Keyword::BLOCKER => "Blocker",
            Keyword::BUGMAN => "Bugman",
            Keyword::CATCHER => "Catcher",
            Keyword::CONSTRUCT => "Construct",
            Keyword::DWARF => "Dwarf",
            Keyword::ELF => "Elf",
            Keyword::GHOUL => "Ghoul",
            Keyword::GNOBLAR => "Gnoblar",
            Keyword::GNOME => "Gnome",
            Keyword::GOBLIN => "Goblin",
            Keyword::HALFLING => "Halfling",
            Keyword::HUMAN => "Human",
            Keyword::LINEMAN => "Lineman",
            Keyword::LIZARDMAN => "Lizardman",
            Keyword::MINOTAUR => "Minotaur",
            Keyword::OGRE => "Ogre",
            Keyword::ORC => "Orc",
            Keyword::RUNNER => "Runner",
            Keyword::SKAVEN => "Skaven",
            Keyword::SKELETON => "Skeleton",
            Keyword::SNAKEMAN => "Snakeman",
            Keyword::SNOTLING => "Snotling",
            Keyword::SPAWN => "Spawn",
            Keyword::SPECIAL => "Special",
            Keyword::SPITE => "Spite",
            Keyword::SQUIRREL => "Squirrel",
            Keyword::THRALL => "Thrall",
            Keyword::THROWER => "Thrower",
            Keyword::TREEMAN => "Treeman",
            Keyword::TROLL => "Troll",
            Keyword::UNDEAD => "Undead",
            Keyword::VAMPIRE => "Vampire",
            Keyword::WEREWOLF => "Werewolf",
            Keyword::WRAITH => "Wraith",
            Keyword::YHETEE => "Yhetee",
            Keyword::ZOAT => "Zoat",
            Keyword::ZOMBIE => "Zombie",
            Keyword::ALL => "all",
            Keyword::UNKNOWN => "Unknown",
        }
    }

    pub fn is_can_get_even_with(self) -> bool {
        // a custom keyword: `new Keyword(name, true, true)` -- can be got even with.
        !matches!(self, Keyword::BIG_GUY | Keyword::BLITZER | Keyword::BLOCKER |
            Keyword::BUGMAN | Keyword::CATCHER | Keyword::LINEMAN | Keyword::RUNNER |
            Keyword::SPECIAL | Keyword::THROWER)
    }

    /// Keyword.forName as the loading revision's jar knows it.
    pub fn for_name(name: &str) -> Self {
        Self::for_name_at(name, crate::model::server_revision::loading_revision())
    }

    /// Upstream `Keyword.isCustom()` (n302).
    pub fn is_custom(self) -> bool { matches!(self, Keyword::CUSTOM(_)) }

    /// Upstream `Keyword.getDisplayName()` (n302): official names unchanged.
    pub fn get_display_name(self) -> String {
        match self { Keyword::CUSTOM(c) => c.display_name(), k => k.get_name().to_string() }
    }

    /// Upstream `compareTo` order (n302): official keywords in declaration order, then custom
    /// ones by lower-case name. For 3.2.0 keywords this is the enum ordinal.
    pub fn sort_key(self) -> (usize, String) {
        match self {
            Keyword::CUSTOM(c) => (usize::MAX, c.key().to_string()),
            k => (Self::OFFICIAL.iter().position(|o| *o == k).unwrap_or(usize::MAX - 1), String::new()),
        }
    }

    /// Every official keyword in declaration (ordinal) order.
    pub const OFFICIAL: [Keyword; 45] = [
        Keyword::MASTER_CHEF, Keyword::VAMPIRE_LORD, Keyword::ANIMAL, Keyword::BEASTMAN,
        Keyword::BIG_GUY, Keyword::BLITZER, Keyword::BLOCKER, Keyword::BUGMAN,
        Keyword::CATCHER, Keyword::CONSTRUCT, Keyword::DWARF, Keyword::ELF,
        Keyword::GHOUL, Keyword::GNOBLAR, Keyword::GNOME, Keyword::GOBLIN,
        Keyword::HALFLING, Keyword::HUMAN, Keyword::LINEMAN, Keyword::LIZARDMAN,
        Keyword::MINOTAUR, Keyword::OGRE, Keyword::ORC, Keyword::RUNNER,
        Keyword::SKAVEN, Keyword::SKELETON, Keyword::SNAKEMAN, Keyword::SNOTLING,
        Keyword::SPAWN, Keyword::SPECIAL, Keyword::SPITE, Keyword::SQUIRREL, Keyword::THRALL,
        Keyword::THROWER, Keyword::TREEMAN, Keyword::TROLL, Keyword::UNDEAD,
        Keyword::VAMPIRE, Keyword::WEREWOLF, Keyword::WRAITH, Keyword::YHETEE,
        Keyword::ZOAT, Keyword::ZOMBIE, Keyword::ALL, Keyword::UNKNOWN,
    ];

    /// Keyword.forName at a revision: Spite and Zoat only from KEYWORDS_SPITE_AND_ZOAT (n34);
    /// custom keywords from CUSTOM_KEYWORDS (n302, `Keyword.forName` at 1121).
    pub fn for_name_at(name: &str, revision: crate::model::server_revision::ServerRevision) -> Self {
        if revision.is_on(crate::model::server_revision::sw::CUSTOM_KEYWORDS) {
            // upstream: blank -> UNKNOWN; OFFICIAL.get(key(name)) (trimmed, any case); else custom
            let official = |n: &str| Self::official_for_name(n, revision) != Keyword::UNKNOWN
                || n.eq_ignore_ascii_case("unknown");
            return match custom_keyword_for_name(name, official) {
                None => Keyword::UNKNOWN,
                Some(Ok(c)) => Keyword::CUSTOM(c),
                Some(Err(trimmed)) => Self::official_for_name(&trimmed, revision),
            };
        }
        Self::official_for_name(name, revision)
    }

    /// The 3.2.0 / 0909 `Keyword.forName`: an official name, any case, else UNKNOWN.
    fn official_for_name(name: &str, revision: crate::model::server_revision::ServerRevision) -> Self {
        if revision.is_on(crate::model::server_revision::sw::KEYWORDS_SPITE_AND_ZOAT) {
            for k in [Keyword::SPITE, Keyword::ZOAT] {
                if crate::util::java_json::java_equals_ignore_case(k.get_name(), name) {
                    return k;
                }
            }
        }
        [
            Keyword::MASTER_CHEF, Keyword::VAMPIRE_LORD, Keyword::ANIMAL, Keyword::BEASTMAN,
            Keyword::BIG_GUY, Keyword::BLITZER, Keyword::BLOCKER, Keyword::BUGMAN,
            Keyword::CATCHER, Keyword::CONSTRUCT, Keyword::DWARF, Keyword::ELF,
            Keyword::GHOUL, Keyword::GNOBLAR, Keyword::GNOME, Keyword::GOBLIN,
            Keyword::HALFLING, Keyword::HUMAN, Keyword::LINEMAN, Keyword::LIZARDMAN,
            Keyword::MINOTAUR, Keyword::OGRE, Keyword::ORC, Keyword::RUNNER,
            Keyword::SKAVEN, Keyword::SKELETON, Keyword::SNAKEMAN, Keyword::SNOTLING,
            Keyword::SPAWN, Keyword::SPECIAL, Keyword::SQUIRREL, Keyword::THRALL,
            Keyword::THROWER, Keyword::TREEMAN, Keyword::TROLL, Keyword::UNDEAD,
            Keyword::VAMPIRE, Keyword::WEREWOLF, Keyword::WRAITH, Keyword::YHETEE,
            Keyword::ZOMBIE, Keyword::ALL, Keyword::UNKNOWN,
        ]
        .iter().copied().find(|k| crate::util::java_json::java_equals_ignore_case(k.get_name(), name))
        .unwrap_or(Keyword::UNKNOWN)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_name_dwarf() {
        assert_eq!(Keyword::for_name("Dwarf"), Keyword::DWARF);
        assert_eq!(Keyword::for_name("dwarf"), Keyword::DWARF);
    }

    #[test]
    fn for_name_unknown_fallback() {
        assert_eq!(Keyword::for_name("nonexistent"), Keyword::UNKNOWN);
    }

    #[test]
    fn big_guy_cannot_get_even_with() {
        assert!(!Keyword::BIG_GUY.is_can_get_even_with());
    }

    #[test]
    fn dwarf_can_get_even_with() {
        assert!(Keyword::DWARF.is_can_get_even_with());
    }

    #[test]
    fn for_name_vampire_returns_vampire() {
        assert_eq!(Keyword::for_name("Vampire"), Keyword::VAMPIRE);
    }


    /// n302 (36ffc0521): upstream `KeywordTest` (ffb-common/src/test/.../model/KeywordTest.java)
    /// at CUSTOM_KEYWORDS; before it every non-official name is UNKNOWN.
    #[test]
    fn custom_keywords_from_the_switch_on() {
        use crate::model::server_revision::ServerRevision;
        let at = |n: &str| Keyword::for_name_at(n, ServerRevision::at("1121").unwrap());
        assert_eq!(Keyword::for_name_at("Kroxigor", ServerRevision::base()), Keyword::UNKNOWN);
        assert_eq!(Keyword::for_name_at("Kroxigor", ServerRevision::at("0909").unwrap()), Keyword::UNKNOWN);
        // forNameResolvesOfficialKeywordIgnoringCase / forNameReturnsUnknownForMissingName
        assert_eq!(at("bIG guY"), Keyword::BIG_GUY);
        assert!(!at("Big Guy").is_custom());
        assert_eq!(at(" big guy "), Keyword::BIG_GUY);
        assert_eq!(at(" "), Keyword::UNKNOWN);
        // customKeywordKeepsSpellingAndCasing
        let k = at("sKink  warrior");
        assert!(k.is_custom());
        assert_eq!(k.get_name(), "sKink  warrior");
        assert!(k.is_can_get_even_with());
        // customKeywordsAreDistinctFromEachOtherAndFromUnknown / ...EqualIgnoringCase
        let kroxigor = at("Kroxigor");
        assert_ne!(kroxigor, at("Fungus"));
        assert_ne!(Keyword::UNKNOWN, kroxigor);
        let lower = at("kroxigor");
        assert_eq!(lower, kroxigor);
        assert_eq!(lower.get_name(), "kroxigor");
        assert_eq!(kroxigor.get_name(), "Kroxigor");
        assert_eq!(lower.sort_key(), kroxigor.sort_key());
        assert_eq!([lower, kroxigor].into_iter().collect::<std::collections::HashSet<_>>().len(), 1);
        // displayName...
        assert_eq!(at("skink  warrior").get_display_name(), "Skink  Warrior");
        assert_eq!(at("mcKroxigor").get_display_name(), "McKroxigor");
        assert_eq!(Keyword::BIG_GUY.get_display_name(), "Big Guy");
        assert_eq!(Keyword::ALL.get_display_name(), "all");
        // sortsOfficialKeywordsInDefinedOrderBeforeCustomOnes
        let mut v = vec![at("zebra"), Keyword::ORC, at("Aardvark"), Keyword::ANIMAL];
        v.sort_by_key(|k| k.sort_key());
        assert_eq!(v, vec![Keyword::ANIMAL, Keyword::ORC, at("Aardvark"), at("zebra")]);
        // customKeywordCanBeRemovedFromSetByNameFromOtherSource
        let mut set: std::collections::HashSet<Keyword> = [at("Kroxigor"), Keyword::ORC].into_iter().collect();
        set.remove(&at("KROXIGOR"));
        assert_eq!(set, [Keyword::ORC].into_iter().collect());
    }
}
