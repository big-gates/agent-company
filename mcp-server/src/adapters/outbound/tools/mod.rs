pub mod finance_tools;
pub mod legal_tools;

use std::sync::Arc;

use crate::application::ports::tool_provider_registry::ToolProviderRegistry;

/// Register all built-in domain tool providers.
pub fn register_default_providers() -> ToolProviderRegistry {
    let mut registry = ToolProviderRegistry::new();
    registry.register(Arc::new(finance_tools::FinanceToolProvider::new()));
    registry.register(Arc::new(legal_tools::LegalToolProvider::new()));
    registry
}
