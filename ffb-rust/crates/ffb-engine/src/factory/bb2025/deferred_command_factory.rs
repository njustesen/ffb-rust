/// Factory for BB2025 deferred commands — 1:1 translation of Java DeferredCommandFactory (bb2025).
///
/// Java registers every `DeferredCommand` subclass's no-arg constructor by id (`initialize`,
/// :50-60, through a class scan) and builds one by name (`forName` :63-65 over `forId` :26-47).
/// Rust has no class scan: the registry is the match in
/// `drop_player_context::deferred_command_for_java_name`, which this factory serves.
pub struct DeferredCommandFactory;

impl DeferredCommandFactory {
    pub fn new() -> Self {
        Self
    }

    /// Java `forName(String)` (:63-65): the command whose id name is `name`, built empty as Java's
    /// no-arg constructor builds it; `None` for a name no command carries. (Java's `forId` throws
    /// `StepException` for an id with no registered class; every `DeferredCommandId` the Rust
    /// engine defines has one, so the name lookup is the whole contract here.)
    pub fn for_name(&self, name: &str) -> Option<std::sync::Arc<dyn crate::step::framework::DeferredCommand>> {
        crate::drop_player_context::deferred_command_for_java_name(name)
    }
}

impl Default for DeferredCommandFactory {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Java forName (:63-65) over forId (:26-47): a known id name builds that command, an
    /// unknown name gives null.
    #[test]
    fn for_name_builds_the_command_with_that_id() {
        let factory = DeferredCommandFactory::new();
        let cmd = factory.for_name("STAND_UP").expect("STAND_UP is registered");
        assert_eq!(cmd.id(), crate::step::framework::DeferredCommandId::StandUp);
        assert!(factory.for_name("NO_SUCH_COMMAND").is_none());
    }
}
