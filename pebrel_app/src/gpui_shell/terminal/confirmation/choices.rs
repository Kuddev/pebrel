//! Codex's displayed one-key choices. A question digit submits the current
//! answer itself; appending Enter could accidentally submit the next question.
use super::*;
use unicode_width::UnicodeWidthChar as _;

pub(super) type Choices = (Fingerprint, String, Vec<String>, Vec<String>, Option<TextReply>);

pub(super) fn describe(
    screen: &str,
    program: &str,
    session_id: Option<&str>,
    mode: TermMode,
    waiting: bool,
) -> Option<Choices> {
    if crate::ai_agents::AgentKind::parse(program) == Some(crate::ai_agents::AgentKind::Claude) {
        return super::claude::describe(screen, program, session_id, mode, waiting);
    }
    if !waiting
        || crate::ai_agents::AgentKind::parse(program) != Some(crate::ai_agents::AgentKind::Codex)
    {
        return None;
    }
    let mut context: Vec<String> = screen
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(24)
        .map(|line| line.trim().to_owned())
        .collect();
    context.reverse();
    let footer = context.last()?.to_ascii_lowercase();
    let question = footer.contains("tab to add notes") && footer.contains("enter to submit");
    let approval = footer == "press enter to confirm or esc to cancel";
    if !question && !approval {
        return None;
    }
    static ROW: OnceLock<Regex> = OnceLock::new();
    let row = ROW.get_or_init(|| Regex::new(r"^(?:[›❯>]\s*)?([1-9])\.\s+(.+)$").unwrap());
    static KEY: OnceLock<Regex> = OnceLock::new();
    let key = KEY.get_or_init(|| Regex::new(r"\(([a-z])\)$").unwrap());
    let mut labels: Vec<String> = Vec::new();
    let mut replies = Vec::new();
    let mut first_row = None;
    let mut continuation = false;
    let mut selected = None;
    let mut other = None;
    for (ix, line) in context[..context.len() - 1].iter().enumerate() {
        let Some(captures) = row.captures(line) else {
            if continuation {
                let label = labels.last_mut()?;
                let next = line.split_whitespace().collect::<Vec<_>>().join(" ");
                // 桌面按列排版的续行也属于选项；宽字符之间的折行不插入多余空格。
                let wide_wrap = label.chars().next_back().zip(next.chars().next()).is_some_and(
                    |(left, right)| left.width() == Some(2) && right.width() == Some(2),
                );
                if !wide_wrap {
                    label.push(' ');
                }
                label.push_str(&next);
                if label.chars().count() > 240 {
                    return None;
                }
            }
            continue;
        };
        continuation = false;
        let number = captures[1].parse::<usize>().ok()?;
        if number != labels.len() + 1 || labels.len() >= 9 {
            return None;
        }
        first_row.get_or_insert(ix);
        if line.starts_with(['›', '❯', '>']) {
            selected = Some(number);
        }
        let label = captures[2].split_whitespace().collect::<Vec<_>>().join(" ");
        if label.chars().count() > 240 {
            return None;
        }
        if question {
            // 数字选中 Other 会直接推进题目。自由回答先用方向键选中，再粘贴备注。
            if label.starts_with("Other") || label.starts_with("None of the above") {
                other = Some(number);
                continue;
            }
            replies.push(number.to_string());
            labels.push(label);
            continuation = true;
        } else {
            let shortcut = key.captures(&label)?;
            replies.push(shortcut[1].to_owned());
            labels.push(label[..shortcut.get(0)?.start()].trim().to_owned());
        }
    }
    if labels.is_empty() {
        return None;
    }
    let first = first_row?;
    let question =
        context[..first].iter().rev().find(|line| !line.starts_with("Question "))?.clone();
    Some((
        Fingerprint {
            context,
            program: program.into(),
            session_id: session_id.map(str::to_owned),
            mode,
        },
        question,
        labels,
        replies,
        mode.contains(TermMode::BRACKETED_PASTE)
            .then(|| other?.checked_sub(selected?).and_then(|steps| u16::try_from(steps).ok()))
            .flatten()
            .map(TextReply::Codex),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    const QUESTION: &str = "Question 1/2 (2 unanswered)\nChoose a scope.\n› 1. Current  Selected directory\n  2. All  Whole workspace\ntab to add notes | enter to submit answer | ←/→ to navigate questions | esc to interrupt";

    #[test]
    fn a_number_submits_only_the_current_question_and_old_buttons_expire() {
        let mut state = ConfirmationState::default();
        let first = state.capture(QUESTION, "codex", Some("s"), TermMode::empty(), true).unwrap();
        assert_eq!(first.choices.len(), 2);
        assert_eq!(
            state.answer_choice(first.id, 1, QUESTION, "codex", Some("s"), TermMode::empty(), true),
            Some(b"2".to_vec())
        );
        assert!(
            state
                .answer_choice(first.id, 1, QUESTION, "codex", Some("s"), TermMode::empty(), true)
                .is_none()
        );
        let second = QUESTION.replace("Question 1/2", "Question 2/2");
        let current = state.capture(&second, "codex", Some("s"), TermMode::empty(), true).unwrap();
        assert_ne!(first.id, current.id);
        assert!(
            state
                .answer_choice(first.id, 0, &second, "codex", Some("s"), TermMode::empty(), true)
                .is_none()
        );
    }

    #[test]
    fn approval_uses_the_advertised_shortcut_and_rejects_unknown_controls() {
        let prompt = "Grant permissions?\n› 1. For this turn (y)\n2. Deny (d)\nPress enter to confirm or esc to cancel";
        let (_, _, labels, replies, _) =
            describe(prompt, "codex", None, TermMode::empty(), true).unwrap();
        assert_eq!(labels, ["For this turn", "Deny"]);
        assert_eq!(replies, ["y", "d"]);
        for invalid in [
            prompt.replace("(d)", "(ctrl+d)"),
            prompt.replace("2. Deny", "4. Deny"),
            prompt.replace("Press enter", "Documentation: press enter"),
        ] {
            assert!(describe(&invalid, "codex", None, TermMode::empty(), true).is_none());
        }
        assert!(describe(prompt, "claude", None, TermMode::empty(), true).is_none());
        assert!(describe(prompt, "codex", None, TermMode::empty(), false).is_none());
    }

    #[test]
    fn wrapped_choice_descriptions_keep_their_text_without_terminal_column_padding() {
        let screen = "Question 1/1 (1 unanswered)\n选择预览主题。\n› 1. Light (Recommended)     Keeps the selected preview\n                            readable.\n  2. 深色                    适合低光环境并保持正\n                            常。\n  3. None of the above      Optionally, add details in\n                            notes (tab).\ntab to add notes | enter to submit answer | esc to interrupt";
        let (_, question, labels, replies, _) =
            describe(screen, "codex", Some("s"), TermMode::empty(), true).unwrap();
        assert_eq!(question, "选择预览主题。");
        assert_eq!(
            labels,
            [
                "Light (Recommended) Keeps the selected preview readable.",
                "深色 适合低光环境并保持正常。"
            ]
        );
        assert_eq!(replies, ["1", "2"]);
    }

    #[test]
    fn other_text_is_bound_to_the_current_selection_and_bracketed_paste() {
        let screen = QUESTION.replace(
            "tab to add notes",
            "  3. None of the above  Add details in notes\ntab to add notes",
        );
        let mut state = ConfirmationState::default();
        let mode = TermMode::BRACKETED_PASTE;
        let request = state.capture(&screen, "codex", Some("s"), mode, true).unwrap();
        assert!(state.can_answer_text(request.id));
        let moved = screen.replace("› 1.", "  1.").replace("  2.", "› 2.");
        assert!(state.answer_text(request.id, &moved, "codex", Some("s"), mode, true).is_none());
        assert_eq!(
            state.answer_text(request.id, &screen, "codex", Some("s"), mode, true),
            Some((TextReply::Codex(2), "Choose a scope.".to_owned()))
        );
        assert!(state.answer_text(request.id, &screen, "codex", Some("s"), mode, true).is_none());
        let mut state = ConfirmationState::default();
        let request = state.capture(&screen, "codex", Some("s"), TermMode::empty(), true).unwrap();
        assert!(!state.can_answer_text(request.id));
    }
}
