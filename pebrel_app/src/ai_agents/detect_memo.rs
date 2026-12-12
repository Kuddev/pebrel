//! Memoize the most recent detector inputs without owning the lookup keys.
use std::collections::HashMap;

use super::{Detection, MEMO_SLOTS};

#[derive(Default)]
pub(super) struct DetectMemo {
    generation: u64,
    slots: HashMap<(String, String), Option<Detection>>,
}

impl DetectMemo {
    /// `None` is a miss; the inner `Option` is the remembered detection.
    pub(super) fn lookup(
        &mut self,
        generation: u64,
        program: &str,
        screen: &str,
    ) -> Option<Option<Detection>> {
        if self.generation != generation {
            self.generation = generation;
            self.slots.clear();
            return None;
        }
        // At most eight keys. Compare borrowed strings rather than making a
        // temporary owned (program, screen) pair just to hash it.
        self.slots.iter().find_map(|((name, text), value)| {
            (name == program && text == screen).then(|| value.clone())
        })
    }

    pub(super) fn publish(&mut self, program: &str, screen: &str, result: Option<Detection>) {
        if self.slots.len() >= MEMO_SLOTS {
            self.slots.clear();
        }
        self.slots.insert((program.to_owned(), screen.to_owned()), result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_agents::{AgentKind, AgentStatus};

    #[test]
    fn hits_include_negative_results_and_compare_both_keys_exactly() {
        let mut memo = DetectMemo::default();
        let result = Detection {
            agent: AgentKind::Codex,
            status: AgentStatus::Working,
            rule_id: "first".into(),
        };
        memo.publish("claude", "same screen", None);
        memo.publish("codex", "same screen", Some(result.clone()));
        assert_eq!(memo.lookup(0, "claude", "same screen"), Some(None));
        assert_eq!(memo.lookup(0, "codex", "same screen"), Some(Some(result)));
        assert_eq!(memo.lookup(0, "codex", "same screen\n"), None);
        assert_eq!(memo.lookup(0, "Codex", "same screen"), None);
        memo.publish("codex", "same screen", None);
        assert_eq!(memo.lookup(0, "codex", "same screen"), Some(None));
        assert_eq!(memo.lookup(1, "claude", "same screen"), None);
        assert_eq!(memo.lookup(1, "codex", "same screen"), None);
    }
}
