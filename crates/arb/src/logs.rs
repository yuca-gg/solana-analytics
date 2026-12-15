//! Shared helpers over a transaction's program log lines.
//!
//! Anchor's `emit!` writes an event as a `Program data: <base64>` log line ([`program_data`]
//! recovers the raw bytes). Which program emitted a given line is NOT part of the line itself; it
//! is implied by the surrounding `Program <id> invoke [n]` / `Program <id> success` frame, so a
//! decoder that must attribute an event to a program tracks that frame stack ([`InvokeStack`]).

use base64::Engine;

/// The raw event bytes of a `Program data: <base64>` log line, or `None` for any other line (or
/// undecodable base64).
pub(crate) fn program_data(line: &str) -> Option<Vec<u8>> {
    let b64 = line.strip_prefix("Program data: ")?;
    base64::engine::general_purpose::STANDARD.decode(b64).ok()
}

/// The program invoke stack implied by the log lines seen so far: push on `Program <id> invoke`,
/// pop on `Program <id> success` / `... failed`. `top()` is the program whose `Program data:` lines
/// are currently being emitted. Malformed logs only mis-scope attribution; nothing panics.
#[derive(Default)]
pub(crate) struct InvokeStack<'a> {
    stack: Vec<&'a str>,
}

impl<'a> InvokeStack<'a> {
    /// Fold one non-`Program data:` log line into the stack.
    pub(crate) fn observe(&mut self, line: &'a str) {
        let Some(rest) = line.strip_prefix("Program ") else {
            return;
        };
        if rest.contains(" invoke [") {
            self.stack.push(rest.split(' ').next().unwrap_or(""));
        } else if rest.ends_with(" success") || rest.contains(" failed") {
            self.stack.pop();
        }
    }

    /// The base58 id of the innermost program currently executing, if any.
    pub(crate) fn top(&self) -> Option<&'a str> {
        self.stack.last().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_data_decodes_only_event_lines() {
        assert_eq!(program_data("Program data: AQID"), Some(vec![1, 2, 3]));
        assert_eq!(program_data("Program log: hello"), None);
        assert_eq!(program_data("Program data: !!!not-base64!!!"), None);
    }

    #[test]
    fn invoke_stack_tracks_the_emitting_program() {
        let lines = [
            "Program AAA invoke [1]",
            "Program BBB invoke [2]",
            "Program BBB success",
            "Program AAA success",
        ];
        let mut s = InvokeStack::default();
        s.observe(lines[0]);
        assert_eq!(s.top(), Some("AAA"));
        s.observe(lines[1]);
        assert_eq!(s.top(), Some("BBB"));
        s.observe(lines[2]);
        assert_eq!(s.top(), Some("AAA"));
        s.observe(lines[3]);
        assert_eq!(s.top(), None);
        // Unbalanced logs never panic.
        s.observe("Program CCC success");
        assert_eq!(s.top(), None);
    }
}
