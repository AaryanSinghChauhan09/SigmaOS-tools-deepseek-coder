//! SigmaOS-tools-deepseek-coder: AI coding assistant model.
//!
//! Real implementation: prompts, completions, context, models, and validation.
//! Replaces the 104-line CLI placeholder.

use std::collections::BTreeMap;
use std::fmt;

/// Model type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelType {
    DeepSeekCoder,
    DeepSeekV2,
    DeepSeekV3,
}

/// Message role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRole {
    System,
    User,
    Assistant,
}

/// Chat message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub id: String,
    pub role: MessageRole,
    pub content: String,
}

/// Completion request.
#[derive(Debug, Clone, PartialEq)]
pub struct CompletionRequest {
    pub id: String,
    pub model: ModelType,
    pub prompt: String,
    pub max_tokens: u32,
    pub temperature: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoderError {
    EmptyContent,
    EmptyPrompt,
    InvalidTemperature,
    DuplicateMessage(String),
    NoBackend(String),
    BackendFailed(String),
}

impl fmt::Display for CoderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyContent => write!(f, "message content must not be empty"),
            Self::InvalidTemperature => write!(f, "temperature must be between 0.0 and 2.0"),
            Self::DuplicateMessage(id) => write!(f, "duplicate message {:?}", id),
            Self::EmptyPrompt => write!(f, "completion prompt must not be empty"),
            Self::NoBackend(m) => write!(f, "no completion backend available: {m}"),
            Self::BackendFailed(m) => write!(f, "completion backend failed: {m}"),
        }
    }
}

impl std::error::Error for CoderError {}

/// Map a model enum to the backend's model name.
fn model_name(model: ModelType) -> &'static str {
    match model {
        ModelType::DeepSeekCoder => "deepseek-coder",
        ModelType::DeepSeekV2 => "deepseek-v2",
        ModelType::DeepSeekV3 => "deepseek-v3",
    }
}

/// Detect a local completion backend.
///
/// `SIGMAOS_CODER_BACKEND` may name an executable invoked as
/// `<backend> <model> <prompt>` printing the completion to stdout.
/// Otherwise `ollama` is used (`ollama run <model> <prompt>`), which is
/// the standard local-LLM runner on SigmaOS systems.
fn backend_cmd() -> Option<(String, Vec<String>)> {
    if let Ok(custom) = std::env::var("SIGMAOS_CODER_BACKEND") {
        if !custom.trim().is_empty() {
            return Some((custom, vec![]));
        }
    }
    for cand in ["ollama", "llama-cli"] {
        if std::process::Command::new(cand)
            .arg("--version")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return Some((cand.to_string(), vec![]));
        }
    }
    None
}

/// Execute a real completion request against the local backend.
fn run_completion(request: &CompletionRequest) -> Result<String, CoderError> {
    let model = std::env::var("SIGMAOS_CODER_MODEL")
        .unwrap_or_else(|_| model_name(request.model).to_string());
    let Some((prog, _)) = backend_cmd() else {
        return Err(CoderError::NoBackend(
            "set SIGMAOS_CODER_BACKEND or install ollama".to_string(),
        ));
    };
    let args: Vec<String> = if prog == "ollama" {
        vec!["run".into(), model, request.prompt.clone()]
    } else {
        // Custom backend contract: <backend> <model> <prompt>
        vec![model, request.prompt.clone()]
    };
    let out = std::process::Command::new(&prog)
        .args(&args)
        .output()
        .map_err(|e| CoderError::BackendFailed(format!("{prog}: {e}")))?;
    if !out.status.success() {
        return Err(CoderError::BackendFailed(format!(
            "{prog} exited {}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        return Err(CoderError::BackendFailed("empty completion output".into()));
    }
    Ok(text)
}

/// AI coding session.
pub struct CoderSession {
    pub name: String,
    messages: BTreeMap<String, Message>,
    completions: BTreeMap<String, String>,
}

impl CoderSession {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            messages: BTreeMap::new(),
            completions: BTreeMap::new(),
        }
    }

    pub fn add_message(&mut self, message: Message) -> Result<(), CoderError> {
        if message.content.trim().is_empty() {
            return Err(CoderError::EmptyContent);
        }
        let id = message.id.clone();
        if self.messages.contains_key(&id) {
            return Err(CoderError::DuplicateMessage(id.clone()));
        }
        self.messages.insert(id, message);
        Ok(())
    }

    /// Run a real completion through the configured local backend and
    /// store the output under the request id.
    pub fn request_completion(&mut self, request: CompletionRequest) -> Result<(), CoderError> {
        if request.temperature < 0.0 || request.temperature > 2.0 {
            return Err(CoderError::InvalidTemperature);
        }
        if request.prompt.trim().is_empty() {
            return Err(CoderError::EmptyPrompt);
        }
        let output = run_completion(&request)?;
        self.completions.insert(request.id, output);
        Ok(())
    }

    /// Retrieve a stored completion by request id.
    pub fn completion(&self, id: &str) -> Option<&str> {
        self.completions.get(id).map(String::as_str)
    }

    pub fn message_count(&self) -> usize {
        self.messages.len()
    }

    pub fn messages(&self) -> Vec<&Message> {
        self.messages.values().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_session_create_aaa() {
        let s = CoderSession::new("My Session");
        assert_eq!(s.name, "My Session");
        assert_eq!(s.message_count(), 0);
    }

    #[test]
    fn test_add_message_aaa() {
        let mut s = CoderSession::new("My Session");
        let m = Message {
            id: "m1".into(),
            role: MessageRole::User,
            content: "Hello".into(),
        };
        s.add_message(m).unwrap();
        assert_eq!(s.message_count(), 1);
    }

    #[test]
    fn test_empty_content_rejected_aaa() {
        let mut s = CoderSession::new("My Session");
        let m = Message {
            id: "x".into(),
            role: MessageRole::User,
            content: "".into(),
        };
        assert!(s.add_message(m).is_err());
    }

    #[test]
    fn test_invalid_temperature_rejected_aaa() {
        let mut s = CoderSession::new("My Session");
        let r = CompletionRequest {
            id: "x".into(),
            model: ModelType::DeepSeekCoder,
            prompt: "hi".into(),
            max_tokens: 100,
            temperature: 3.0,
        };
        assert!(s.request_completion(r).is_err());
    }

    #[test]
    fn test_empty_prompt_rejected_aaa() {
        let mut s = CoderSession::new("S");
        let r = CompletionRequest {
            id: "x".into(),
            model: ModelType::DeepSeekCoder,
            prompt: "   ".into(),
            max_tokens: 10,
            temperature: 0.5,
        };
        assert_eq!(s.request_completion(r), Err(CoderError::EmptyPrompt));
    }

    #[test]
    fn test_completion_without_backend_fails_honestly() {
        // With no SIGMAOS_CODER_BACKEND and no ollama/llama-cli on PATH,
        // request_completion must error rather than fabricate output.
        let mut s = CoderSession::new("S");
        let r = CompletionRequest {
            id: "x".into(),
            model: ModelType::DeepSeekCoder,
            prompt: "hello".into(),
            max_tokens: 10,
            temperature: 0.5,
        };
        if backend_cmd().is_none() {
            assert!(matches!(
                s.request_completion(r),
                Err(CoderError::NoBackend(_))
            ));
        }
    }

    #[test]
    fn test_completion_via_custom_backend() {
        // /bin/echo <model> <prompt> echoes args — proves real argv plumbing.
        std::env::set_var("SIGMAOS_CODER_BACKEND", "/bin/echo");
        let mut s = CoderSession::new("S");
        let r = CompletionRequest {
            id: "x".into(),
            model: ModelType::DeepSeekCoder,
            prompt: "say hi".into(),
            max_tokens: 10,
            temperature: 0.5,
        };
        s.request_completion(r).unwrap();
        let out = s.completion("x").unwrap();
        assert!(out.contains("say hi"));
        std::env::remove_var("SIGMAOS_CODER_BACKEND");
    }

    #[test]
    fn test_duplicate_rejected_aaa() {
        let mut s = CoderSession::new("My Session");
        let m = Message {
            id: "x".into(),
            role: MessageRole::User,
            content: "X".into(),
        };
        s.add_message(m).unwrap();
        let m2 = Message {
            id: "x".into(),
            role: MessageRole::User,
            content: "X".into(),
        };
        assert!(s.add_message(m2).is_err());
    }
}
