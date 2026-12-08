use crate::pass_result::PassResult;

/// 1:1 translation of com.fumbbl.ffb.factory.PassResultFactory (it lives beside `PassResult`,
/// which is an ffb-mechanics type here).
pub struct PassResultFactory;

impl Default for PassResultFactory {
    fn default() -> Self { Self }
}

const ALL: [PassResult; 5] = [
    PassResult::FUMBLE,
    PassResult::SAVED_FUMBLE,
    PassResult::WILDLY_INACCURATE,
    PassResult::INACCURATE,
    PassResult::ACCURATE,
];

impl PassResultFactory {
    /// Java `forName` (:14-19): `PassResult.valueOf(pName)` when provided, else null. `valueOf`
    /// of an unknown name throws in Java; Rust answers `None`.
    pub fn for_name(&self, name: &str) -> Option<PassResult> {
        if name.is_empty() {
            return None;
        }
        ALL.iter().copied().find(|r| r.get_name() == name)
    }

    pub fn initialize(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PassResultFactory.forName :14-19: the constant name, exactly.
    #[test]
    fn for_name_is_the_constant_name() {
        assert_eq!(PassResultFactory.for_name("WILDLY_INACCURATE"), Some(PassResult::WILDLY_INACCURATE));
        assert_eq!(PassResultFactory.for_name("accurate"), None);
        assert_eq!(PassResultFactory.for_name(""), None);
    }
}
