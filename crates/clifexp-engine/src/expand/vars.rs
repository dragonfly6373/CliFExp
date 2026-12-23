use std::collections::BTreeMap;

use clifexp_platform::path::Platform;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarValue {
    Scalar(String),
    Array(Vec<String>),
}

impl From<&str> for VarValue {
    fn from(value: &str) -> Self {
        Self::Scalar(value.to_owned())
    }
}

impl From<String> for VarValue {
    fn from(value: String) -> Self {
        Self::Scalar(value)
    }
}

impl From<Vec<String>> for VarValue {
    fn from(values: Vec<String>) -> Self {
        Self::Array(values)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Vars {
    values: BTreeMap<String, VarValue>,
}

impl Vars {
    #[must_use]
    pub fn from_env() -> Self {
        let mut vars = Self::default();
        for (name, value) in std::env::vars_os() {
            vars.set(name.to_string_lossy(), value.to_string_lossy().into_owned());
        }
        vars
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<VarValue>) {
        self.values.insert(name.into(), value.into());
    }

    #[must_use]
    pub fn with(mut self, name: impl Into<String>, value: impl Into<VarValue>) -> Self {
        self.set(name, value);
        self
    }

    #[must_use]
    pub fn get(&self, name: &str, platform: Platform) -> Option<&VarValue> {
        self.values.get(name).or_else(|| {
            platform
                .is_windows()
                .then(|| {
                    self.values
                        .iter()
                        .find(|(key, _)| key.eq_ignore_ascii_case(name))
                        .map(|(_, v)| v)
                })
                .flatten()
        })
    }
}
