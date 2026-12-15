//! Provider adapters — implementations of [`oxdive_core::provider::Provider`],
//! one per transport (`context/decisions/provider-spi.md`).

/// OpenAI-compatible tool loop — Ollama, Ninfer, LiteLLM, vLLM, OpenAI.
/// WI-0006.
pub mod compat {
    // WI-0006 lands the implementation.
}

/// ACP adapter — `devin acp`, `hermes acp`, codex, claude, gemini via the
/// agent-client-protocol SDK + rmcp bridge. WI-0008.
pub mod acp {
    // WI-0008 lands the implementation.
}

/// Devin Cloud REST adapter — delegated sessions + status surfacing.
/// WI-0009.
pub mod devincloud {
    // WI-0009 lands the implementation.
}

/// GUI-model adapter — UI-TARS-2/OpenCUA native action-format parsing.
/// WI-0013.
pub mod guimodel {
    // WI-0013 lands the implementation.
}
