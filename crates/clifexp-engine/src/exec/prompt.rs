use std::collections::VecDeque;
use std::sync::Mutex;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Yes,
    No,
    All,
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptRequest {
    pub prompt: String,
    pub allow_all: bool,
}

impl PromptRequest {
    #[must_use]
    pub fn yes_no(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            allow_all: false,
        }
    }

    #[must_use]
    pub fn with_all(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            allow_all: true,
        }
    }
}

pub trait Prompter: Send + Sync {
    fn ask(&self, request: &PromptRequest) -> Choice;
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoPrompter;

impl Prompter for NoPrompter {
    fn ask(&self, _request: &PromptRequest) -> Choice {
        Choice::No
    }
}

#[derive(Debug, Default)]
pub struct ScriptedPrompter {
    answers: Mutex<VecDeque<Choice>>,
    asked: Mutex<Vec<PromptRequest>>,
}

impl ScriptedPrompter {
    #[must_use]
    pub fn new(answers: impl IntoIterator<Item = Choice>) -> Self {
        Self {
            answers: Mutex::new(answers.into_iter().collect()),
            asked: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn asked(&self) -> Vec<PromptRequest> {
        self.asked.lock().map_or_default(|asked| asked.clone())
    }
}

impl Prompter for ScriptedPrompter {
    fn ask(&self, request: &PromptRequest) -> Choice {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(request.clone());
        }
        self.answers
            .lock()
            .ok()
            .and_then(|mut answers| answers.pop_front())
            .unwrap_or(Choice::Cancel)
    }
}
