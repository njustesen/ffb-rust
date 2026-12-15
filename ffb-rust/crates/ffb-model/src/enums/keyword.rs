/// 1:1 translation of `com.fumbbl.ffb.model.Keyword`.
/// Position keywords define what category a position belongs to (e.g. Lineman, Big Guy, Thrower).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(non_camel_case_types)]
pub enum Keyword {
    MASTER_CHEF,
    VAMPIRE_LORD,
    ANIMAL,
    BEASTMAN,
    BIG_GUY,
    BLITZER,
    BLOCKER,
    BUGMAN,
    CATCHER,
    CONSTRUCT,
    DWARF,
    ELF,
    GHOUL,
    GNOBLAR,
    GNOME,
    GOBLIN,
    HALFLING,
    HUMAN,
    LINEMAN,
    LIZARDMAN,
    MINOTAUR,
    OGRE,
    ORC,
    RUNNER,
    SKAVEN,
    SKELETON,
    SNAKEMAN,
    SNOTLING,
    SPAWN,
    SPECIAL,
    /// n34 (8385b50d2, 04-19): resolves by name only from KEYWORDS_SPITE_AND_ZOAT on.
    SPITE,
    SQUIRREL,
    THRALL,
    THROWER,
    TREEMAN,
    TROLL,
    UNDEAD,
    VAMPIRE,
    WEREWOLF,
    WRAITH,
    YHETEE,
    /// n34 (8385b50d2, 04-19): resolves by name only from KEYWORDS_SPITE_AND_ZOAT on.
    ZOAT,
    ZOMBIE,
    ALL,
    UNKNOWN,
    /// Upstream custom keyword (n302 36ffc0521, CUSTOM_KEYWORDS); see
    /// [`crate::model::keyword::CustomKeyword`].
    CUSTOM(crate::model::keyword::CustomKeyword),
}

impl Keyword {
    /// Java: Keyword.getName() — display name of the keyword.
    pub fn get_name(self) -> &'static str {
        match self {
            Keyword::CUSTOM(c)     => c.name(),
            Keyword::MASTER_CHEF   => "Master Chef",
            Keyword::VAMPIRE_LORD  => "Vampire Lord",
            Keyword::ANIMAL        => "Animal",
            Keyword::BEASTMAN      => "Beastman",
            Keyword::BIG_GUY       => "Big Guy",
            Keyword::BLITZER       => "Blitzer",
            Keyword::BLOCKER       => "Blocker",
            Keyword::BUGMAN        => "Bugman",
            Keyword::CATCHER       => "Catcher",
            Keyword::CONSTRUCT     => "Construct",
            Keyword::DWARF         => "Dwarf",
            Keyword::ELF           => "Elf",
            Keyword::GHOUL         => "Ghoul",
            Keyword::GNOBLAR       => "Gnoblar",
            Keyword::GNOME         => "Gnome",
            Keyword::GOBLIN        => "Goblin",
            Keyword::HALFLING      => "Halfling",
            Keyword::HUMAN         => "Human",
            Keyword::LINEMAN       => "Lineman",
            Keyword::LIZARDMAN     => "Lizardman",
            Keyword::MINOTAUR      => "Minotaur",
            Keyword::OGRE          => "Ogre",
            Keyword::ORC           => "Orc",
            Keyword::RUNNER        => "Runner",
            Keyword::SKAVEN        => "Skaven",
            Keyword::SKELETON      => "Skeleton",
            Keyword::SNAKEMAN      => "Snakeman",
            Keyword::SNOTLING      => "Snotling",
            Keyword::SPAWN         => "Spawn",
            Keyword::SPECIAL       => "Special",
            Keyword::SPITE         => "Spite",
            Keyword::SQUIRREL      => "Squirrel",
            Keyword::THRALL        => "Thrall",
            Keyword::THROWER       => "Thrower",
            Keyword::TREEMAN       => "Treeman",
            Keyword::TROLL         => "Troll",
            Keyword::UNDEAD        => "Undead",
            Keyword::VAMPIRE       => "Vampire",
            Keyword::WEREWOLF      => "Werewolf",
            Keyword::WRAITH        => "Wraith",
            Keyword::YHETEE        => "Yhetee",
            Keyword::ZOAT          => "Zoat",
            Keyword::ZOMBIE        => "Zombie",
            Keyword::ALL           => "all",
            Keyword::UNKNOWN       => "Unknown",
        }
    }

    /// Java: Keyword.forName(String) — case-insensitive lookup by display name, as the jar of the
    /// loading revision knows it ([`crate::model::server_revision::loading_revision`]).
    pub fn for_name(name: &str) -> Keyword {
        Self::for_name_at(name, crate::model::server_revision::loading_revision())
    }

    /// Keyword.forName at a server revision: Spite and Zoat exist from KEYWORDS_SPITE_AND_ZOAT
    /// (n34 8385b50d2, `Keyword.java:39,50` at 0909); the 3.2.0 enum has neither (UNKNOWN).
    pub fn for_name_at(name: &str, revision: crate::model::server_revision::ServerRevision) -> Keyword {
        // CUSTOM_KEYWORDS (n302 36ffc0521; `Keyword.forName` at 1121): blank -> UNKNOWN, an
        // official name trimmed in any case, anything else a custom keyword keeping its spelling.
        if revision.is_on(crate::model::server_revision::sw::CUSTOM_KEYWORDS) {
            let official = |n: &str| Self::official_for_name(n, revision) != Keyword::UNKNOWN
                || n.eq_ignore_ascii_case("unknown");
            return match crate::model::keyword::custom_keyword_for_name(name, official) {
                None => Keyword::UNKNOWN,
                Some(Ok(c)) => Keyword::CUSTOM(c),
                Some(Err(trimmed)) => Self::official_for_name(&trimmed, revision),
            };
        }
        Self::official_for_name(name, revision)
    }

    /// Upstream `Keyword.isCustom()` (n302).
    pub fn is_custom(self) -> bool { matches!(self, Keyword::CUSTOM(_)) }

    /// Upstream `Keyword.getDisplayName()` (n302): official names unchanged.
    pub fn get_display_name(self) -> String {
        match self { Keyword::CUSTOM(c) => c.display_name(), k => k.get_name().to_string() }
    }

    /// `Keyword.compareTo` (3.2.0: the enum ordinal; n302: official keywords in declaration
    /// order, then custom ones by `key(name)`).
    pub fn sort_key(self) -> (usize, String) {
        match self {
            Keyword::CUSTOM(c) => (usize::MAX, c.key().to_string()),
            k => {
                let m = crate::model::keyword::Keyword::for_name_at(k.get_name(), crate::model::server_revision::ServerRevision::newest());
                (crate::model::keyword::Keyword::OFFICIAL.iter().position(|o| *o == m).unwrap_or(usize::MAX - 1), String::new())
            }
        }
    }

    /// The 3.2.0 / 0909 lookup: an official name, any case, else UNKNOWN.
    fn official_for_name(name: &str, revision: crate::model::server_revision::ServerRevision) -> Keyword {
        let lower = name.to_lowercase();
        let newer = revision.is_on(crate::model::server_revision::sw::KEYWORDS_SPITE_AND_ZOAT);
        match lower.as_str() {
            "spite" if newer => Keyword::SPITE,
            "zoat" if newer => Keyword::ZOAT,
            "master chef"  => Keyword::MASTER_CHEF,
            "vampire lord" => Keyword::VAMPIRE_LORD,
            "animal"       => Keyword::ANIMAL,
            "beastman"     => Keyword::BEASTMAN,
            "big guy"      => Keyword::BIG_GUY,
            "blitzer"      => Keyword::BLITZER,
            "blocker"      => Keyword::BLOCKER,
            "bugman"       => Keyword::BUGMAN,
            "catcher"      => Keyword::CATCHER,
            "construct"    => Keyword::CONSTRUCT,
            "dwarf"        => Keyword::DWARF,
            "elf"          => Keyword::ELF,
            "ghoul"        => Keyword::GHOUL,
            "gnoblar"      => Keyword::GNOBLAR,
            "gnome"        => Keyword::GNOME,
            "goblin"       => Keyword::GOBLIN,
            "halfling"     => Keyword::HALFLING,
            "human"        => Keyword::HUMAN,
            "lineman"      => Keyword::LINEMAN,
            "lizardman"    => Keyword::LIZARDMAN,
            "minotaur"     => Keyword::MINOTAUR,
            "ogre"         => Keyword::OGRE,
            "orc"          => Keyword::ORC,
            "runner"       => Keyword::RUNNER,
            "skaven"       => Keyword::SKAVEN,
            "skeleton"     => Keyword::SKELETON,
            "snakeman"     => Keyword::SNAKEMAN,
            "snotling"     => Keyword::SNOTLING,
            "spawn"        => Keyword::SPAWN,
            "special"      => Keyword::SPECIAL,
            "squirrel"     => Keyword::SQUIRREL,
            "thrall"       => Keyword::THRALL,
            "thrower"      => Keyword::THROWER,
            "treeman"      => Keyword::TREEMAN,
            "troll"        => Keyword::TROLL,
            "undead"       => Keyword::UNDEAD,
            "vampire"      => Keyword::VAMPIRE,
            "werewolf"     => Keyword::WEREWOLF,
            "wraith"       => Keyword::WRAITH,
            "yhetee"       => Keyword::YHETEE,
            "zombie"       => Keyword::ZOMBIE,
            "all"          => Keyword::ALL,
            _              => Keyword::UNKNOWN,
        }
    }

    /// Java: Keyword.isCanGetEvenWith() — whether Getting Even can target this position type.
    /// Most keywords return true; BIG_GUY, BLOCKER, BLITZER, BUGMAN, CATCHER, RUNNER, SPECIAL,
    /// LINEMAN, THROWER return false (denoted by `false` in the Java constructor).
    pub fn is_can_get_even_with(self) -> bool {
        !matches!(
            self,
            Keyword::BIG_GUY
                | Keyword::BLITZER
                | Keyword::BLOCKER
                | Keyword::BUGMAN
                | Keyword::CATCHER
                | Keyword::LINEMAN
                | Keyword::RUNNER
                | Keyword::SPECIAL
                | Keyword::THROWER
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn for_name_lineman_round_trip() {
        let kw = Keyword::for_name("Lineman");
        assert_eq!(kw, Keyword::LINEMAN);
        assert_eq!(kw.get_name(), "Lineman");
    }

    #[test]
    fn for_name_case_insensitive() {
        assert_eq!(Keyword::for_name("big guy"), Keyword::BIG_GUY);
        assert_eq!(Keyword::for_name("BIG GUY"), Keyword::BIG_GUY);
        assert_eq!(Keyword::for_name("Vampire Lord"), Keyword::VAMPIRE_LORD);
    }

    #[test]
    fn for_name_unknown_returns_unknown() {
        assert_eq!(Keyword::for_name("not a keyword"), Keyword::UNKNOWN);
    }

    /// The Java oracle's Keyword enum has no Zoat or Spite: a star's "Zoat" position keyword
    /// resolves to UNKNOWN, and Getting Even reports keyword "Unknown" (high_elf vs halfling
    /// bb2025 seed 2, Zolcath the Zoat).
    #[test]
    fn zoat_and_spite_are_not_java_keywords() {
        assert_eq!(Keyword::for_name("Zoat"), Keyword::UNKNOWN);
        assert_eq!(Keyword::for_name("Spite"), Keyword::UNKNOWN);
        assert_eq!(Keyword::UNKNOWN.get_name(), "Unknown");
    }

    /// n34 (8385b50d2): from KEYWORDS_SPITE_AND_ZOAT the names resolve (Keyword.java:39,50 at 0909).
    #[test]
    fn zoat_and_spite_resolve_from_the_switch_on() {
        use crate::model::server_revision::ServerRevision;
        let at = |t| ServerRevision::at(t).unwrap();
        assert_eq!(Keyword::for_name_at("Zoat", ServerRevision::base()), Keyword::UNKNOWN);
        assert_eq!(Keyword::for_name_at("Zoat", at("0909")), Keyword::ZOAT);
        assert_eq!(Keyword::for_name_at("spite", at("0909")), Keyword::SPITE);
        assert_eq!(Keyword::ZOAT.get_name(), "Zoat");
        assert!(Keyword::ZOAT.is_can_get_even_with() && Keyword::SPITE.is_can_get_even_with());
        // declaration order (Getting Even sorts by ordinal): Spite after Special, Zoat before Zombie
        let m = |k: crate::model::keyword::Keyword| k.sort_key();
        use crate::model::keyword::Keyword as M;
        assert!(m(M::SPECIAL) < m(M::SPITE) && m(M::SPITE) < m(M::SQUIRREL));
        assert!(m(M::YHETEE) < m(M::ZOAT) && m(M::ZOAT) < m(M::ZOMBIE));
    }

    #[test]
    fn all_named_keywords_have_unique_names() {
        let all = [
            Keyword::MASTER_CHEF, Keyword::VAMPIRE_LORD, Keyword::ANIMAL, Keyword::BEASTMAN,
            Keyword::BIG_GUY, Keyword::BLITZER, Keyword::BLOCKER, Keyword::BUGMAN,
            Keyword::CATCHER, Keyword::CONSTRUCT, Keyword::DWARF, Keyword::ELF,
            Keyword::GHOUL, Keyword::GNOBLAR, Keyword::GNOME, Keyword::GOBLIN,
            Keyword::HALFLING, Keyword::HUMAN, Keyword::LINEMAN, Keyword::LIZARDMAN,
            Keyword::MINOTAUR, Keyword::OGRE, Keyword::ORC, Keyword::RUNNER,
            Keyword::SKAVEN, Keyword::SKELETON, Keyword::SNAKEMAN, Keyword::SNOTLING,
            Keyword::SPAWN, Keyword::SPECIAL, Keyword::SQUIRREL,
            Keyword::THRALL, Keyword::THROWER, Keyword::TREEMAN, Keyword::TROLL,
            Keyword::UNDEAD, Keyword::VAMPIRE, Keyword::WEREWOLF, Keyword::WRAITH,
            Keyword::YHETEE, Keyword::ZOMBIE, Keyword::ALL,
        ];
        let names: std::collections::HashSet<_> = all.iter().map(|k| k.get_name()).collect();
        assert_eq!(names.len(), all.len(), "all keywords must have unique names");
    }

    #[test]
    fn is_can_get_even_with_big_guy_false() {
        assert!(!Keyword::BIG_GUY.is_can_get_even_with());
        assert!(!Keyword::LINEMAN.is_can_get_even_with());
        assert!(!Keyword::BLITZER.is_can_get_even_with());
    }

    #[test]
    fn is_can_get_even_with_vampire_true() {
        assert!(Keyword::VAMPIRE.is_can_get_even_with());
        assert!(Keyword::ZOMBIE.is_can_get_even_with());
        assert!(Keyword::TROLL.is_can_get_even_with());
    }

    #[test]
    fn for_name_all_variants_roundtrip() {
        let cases = [
            ("Lineman", Keyword::LINEMAN),
            ("Vampire Lord", Keyword::VAMPIRE_LORD),
            ("Big Guy", Keyword::BIG_GUY),
            ("Blocker", Keyword::BLOCKER),
            ("Thrall", Keyword::THRALL),
        ];
        for (name, expected) in cases {
            assert_eq!(Keyword::for_name(name), expected, "failed for {}", name);
        }
    }

    /// n302 (36ffc0521): a custom keyword survives `forName` from CUSTOM_KEYWORDS on and sorts
    /// after the official ones (Getting Even keyword order, `Keyword.compareTo`).
    #[test]
    fn custom_keyword_resolves_and_sorts_last_from_the_switch_on() {
        use crate::model::server_revision::ServerRevision;
        let on = ServerRevision::at("1121").unwrap();
        assert_eq!(Keyword::for_name_at("Kroxigor", ServerRevision::base()), Keyword::UNKNOWN);
        let k = Keyword::for_name_at("Kroxigor", on);
        assert!(k.is_custom() && k.get_name() == "Kroxigor");
        assert_eq!(Keyword::for_name_at("kroxigor", on), k);
        assert!(Keyword::ZOMBIE.sort_key() < k.sort_key() && Keyword::ANIMAL.sort_key() < Keyword::ORC.sort_key());
    }
}
