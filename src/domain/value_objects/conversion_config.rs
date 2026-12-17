use serde::{Deserialize, Serialize};

/// Configuration for ASCII art conversion
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionConfig {
    pub width: u32,
}

impl ConversionConfig {
    /// Create a new conversion configuration
    pub fn new(width: u32) -> Self {
        Self { width }
    }

    /// Validate the configuration
    pub fn is_valid(&self) -> bool {
        self.width > 0 && self.width <= 1000
    }
}

impl Default for ConversionConfig {
    fn default() -> Self {
        Self::new(100)
    }
}
