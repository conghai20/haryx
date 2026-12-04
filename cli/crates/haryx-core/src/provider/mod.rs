//! The AI coding tools HaryX manages besides Claude Code.
//!
//! Claude keeps its own modules (`switcher`, `session_manager`, `usage_history`): they hold years of
//! cswap compatibility that the other tools do not need. Each other tool gets one small module here
//! that reuses the generic parts (the credential store, the usage report, the process launcher).

pub mod gemini;

/// A tool HaryX keeps accounts for. Claude is the default everywhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Provider {
    Claude,
    Gemini,
}

impl Provider {
    /// The name used on the command line and in JSON (`--provider gemini`, `"provider": "gemini"`).
    pub fn parse(name: &str) -> Option<Provider> {
        match name.trim().to_ascii_lowercase().as_str() {
            "claude" => Some(Provider::Claude),
            "gemini" => Some(Provider::Gemini),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Provider::Claude => "claude",
            Provider::Gemini => "gemini",
        }
    }

    /// The tool's name in messages.
    pub fn label(self) -> &'static str {
        match self {
            Provider::Claude => "Claude",
            Provider::Gemini => "Gemini",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_ignore_case() {
        for p in [Provider::Claude, Provider::Gemini] {
            assert_eq!(Provider::parse(p.name()), Some(p));
        }
        assert_eq!(Provider::parse(" Gemini "), Some(Provider::Gemini));
        assert_eq!(Provider::parse("antigravity"), None);
    }
}
