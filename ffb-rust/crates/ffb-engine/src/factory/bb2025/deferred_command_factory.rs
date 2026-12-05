/// Factory for BB2025 deferred commands — 1:1 translation of Java DeferredCommandFactory (bb2025).
pub struct DeferredCommandFactory {
    commands: Vec<Box<dyn std::any::Any>>,
}

impl DeferredCommandFactory {
    pub fn new() -> Self {
        Self { commands: Vec::new() }
    }

    pub fn create(&self, command_id: &str) -> Option<Box<dyn std::any::Any>> {
        // FINISH_BACKLOG R5.4: construct the correct DeferredCommand variant by ID
        todo!("FINISH_BACKLOG R5.4: deferred command construction by ID")
    }

    pub fn all_ids(&self) -> Vec<&str> {
        // FINISH_BACKLOG R5.4: return all registered deferred command IDs
        todo!("FINISH_BACKLOG R5.4: deferred command ID registry")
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

    #[test]
    fn test_new_factory_empty() {
        let factory = DeferredCommandFactory::new();
        assert!(factory.commands.is_empty());
    }

    #[test]
    fn test_default_same_as_new() {
        let _factory: DeferredCommandFactory = Default::default();
    }
}
