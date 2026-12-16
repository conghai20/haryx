//! The AI coding tools HaryX manages besides Claude Code.
//!
//! Claude keeps its own modules (`switcher`, `session_manager`, `usage_history`): they hold years of
//! cswap compatibility that the other tools do not need. Each other tool gets one small module here
//! that reuses the generic parts (the credential store, the usage report, the process launcher).

pub mod antigravity;
pub mod codex;
pub mod feed;
pub mod gemini;
pub mod lease;
pub mod swap;

/// A tool HaryX keeps accounts for. Claude is the default everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Claude,
    Gemini,
    Antigravity,
    Codex,
    Grok,
    Copilot,
    Zed,
    Kiro,
}

impl Provider {
    /// Every provider, in the order the apps list them.
    pub const ALL: [Provider; 8] = [
        Provider::Claude,
        Provider::Gemini,
        Provider::Antigravity,
        Provider::Codex,
        Provider::Grok,
        Provider::Copilot,
        Provider::Zed,
        Provider::Kiro,
    ];

    /// The name used on the command line and in JSON (`--provider gemini`, `"provider": "gemini"`).
    pub fn parse(name: &str) -> Option<Provider> {
        match name.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Provider::Claude),
            "gemini" => Some(Provider::Gemini),
            "antigravity" | "agy" => Some(Provider::Antigravity),
            "codex" => Some(Provider::Codex),
            "grok" => Some(Provider::Grok),
            "copilot" => Some(Provider::Copilot),
            "zed" => Some(Provider::Zed),
            "kiro" => Some(Provider::Kiro),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Gemini => "gemini",
            Provider::Antigravity => "antigravity",
            Provider::Codex => "codex",
            Provider::Grok => "grok",
            Provider::Copilot => "copilot",
            Provider::Zed => "zed",
            Provider::Kiro => "kiro",
        }
    }

    /// The tool's name in messages.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Gemini => "Gemini",
            Provider::Antigravity => "Antigravity",
            Provider::Codex => "Codex",
            Provider::Grok => "Grok",
            Provider::Copilot => "GitHub Copilot",
            Provider::Zed => "Zed",
            Provider::Kiro => "Kiro",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_ignore_case() {
        for p in Provider::ALL {
            assert_eq!(Provider::parse(p.name()), Some(p));
        }
        assert_eq!(Provider::parse(" Gemini "), Some(Provider::Gemini));
        assert_eq!(Provider::parse("agy"), Some(Provider::Antigravity));
        assert_eq!(Provider::parse("CODEX"), Some(Provider::Codex));
        assert_eq!(Provider::parse("Copilot"), Some(Provider::Copilot));
        assert_eq!(Provider::parse("openai"), None);
    }
}
