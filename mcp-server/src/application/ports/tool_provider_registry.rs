use std::collections::HashMap;
use std::sync::Arc;

use super::tool_provider::ToolProvider;

/// Central registry mapping domain types to their ToolProvider implementations.
pub struct ToolProviderRegistry {
    providers: HashMap<String, Arc<dyn ToolProvider>>,
}

impl ToolProviderRegistry {
    pub fn new() -> Self {
        Self {
            providers: HashMap::new(),
        }
    }

    /// Register a tool provider for a specific domain type.
    pub fn register(&mut self, provider: Arc<dyn ToolProvider>) {
        self.providers
            .insert(provider.domain_type().to_string(), provider);
    }

    /// Get the tool provider for a domain type.
    pub fn get(&self, domain_type: &str) -> Option<&Arc<dyn ToolProvider>> {
        self.providers.get(domain_type)
    }

    /// List all registered domain types.
    pub fn list_domains(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }
}

impl Default for ToolProviderRegistry {
    fn default() -> Self {
        Self::new()
    }
}
