/// Configuration for the headhitter module.
///
/// Currently the module has no tunable parameters beyond on/off.
///
/// # Example
///
/// ```rust
/// let cfg = HeadhitterConfig::new();
/// ```
#[derive(Clone, Debug)]
pub struct HeadhitterConfig {
    _private: (),
}

impl Default for HeadhitterConfig {
    fn default() -> Self {
        Self { _private: () }
    }
}

impl HeadhitterConfig {
    /// Create a new default `HeadhitterConfig`.
    pub fn new() -> Self {
        Self::default()
    }
}
