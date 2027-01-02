//! Claude 的普通单选、Other 输入和最终复核有不同的提交时机。
use super::*;

struct Row {
    number: usize,
    selected: bool,
    label: String,
}

struct Form {
    context: Vec<String>,
    question: String,
    rows: Vec<Row>,
    review: bool,
}

fn separator(line: &str) -> bool {
    !line.is_empty() && line.chars().all(|ch| matches!(ch, '─' | '━' | '╌' | '═' | '-' | ' '))
}

fn form(screen: &str) -> Option<Form> {
    let mut context: Vec<String> = screen
        .lines()
        .rev()
        .filter(|line| !line.trim().is_empty())
        .take(40)
        .map(|line| line.trim().to_owned())
        .collect();
    context.reverse();
    let footer = context.last()?.to_ascii_lowercase();
    let review = context.iter().any(|line| line == "Review your answers")
        && context.iter().any(|line| line == "Ready to submit your answers?");
    if !review
        && !(footer.starts_with("enter to select")
            && footer.ends_with("esc to cancel")
            && footer.contains("navigate")
            && !footer.contains("notes"))
    {
        return None;
    }
    static ROW: OnceLock<Regex> = OnceLock::new();
    let pattern = ROW.get_or_init(|| {
        Regex::new(r"^(?P<mark>[>❯›]\s*)?(?P<number>[1-9])\.\s+(?P<label>.+)$").unwrap()
    });
    let mut rows: Vec<Row> = Vec::new();
    let mut first = None;
    for (index, line) in context.iter().enumerate() {
        if let Some(captures) = pattern.captures(line) {
            let number = captures["number"].parse::<usize>().ok()?;
            if number != rows.len() + 1 || rows.len() >= 9 {
                return None;
            }
            let label = captures["label"].trim().to_owned();
            // checkbox/preview 的数字只切换状态，不能套用普通单选的立即提交。
            if label.starts_with(['[', '☐', '☑', '◉', '○']) {
                return None;
            }
            first.get_or_insert(index);
            rows.push(Row { number, selected: captures.name("mark").is_some(), label });
        } else if let Some(row) = rows.last_mut() {
            if separator(line) || line.to_ascii_lowercase().starts_with("enter to ") {
                continue;
            }
            row.label.push(' ');
            row.label.push_str(line);
            if row.label.chars().count() > 480 {
                return None;
            }
        }
    }
    let first = first?;
    let question = if review {
        if rows.len() != 2 || rows[0].label != "Submit answers" || rows[1].label != "Cancel" {
            return None;
        }
        "Ready to submit your answers?".to_owned()
    } else {
        let start = context[..first]
            .iter()
            .rposition(|line| separator(line) || line.starts_with('←'))
            .map_or(0, |i| i + 1);
        let question = context[start..first].join(" ");
        if question.is_empty() || question.chars().count() > 600 {
            return None;
        }
        question
    };
    Some(Form { context, question, rows, review })
}

pub(super) fn describe(
    screen: &str,
    program: &str,
    session_id: Option<&str>,
    mode: TermMode,
    waiting: bool,
) -> Option<choices::Choices> {
    if !waiting
        || crate::ai_agents::AgentKind::parse(program) != Some(crate::ai_agents::AgentKind::Claude)
    {
        return None;
    }
    let form = form(screen)?;
    let other = form
        .rows
        .iter()
        .find(|row| row.label == "Type something." || row.label == "Type something");
    if !form.review
        && (other.is_none() || !form.rows.iter().any(|row| row.label == "Chat about this"))
    {
        return None;
    }
    if other.is_some_and(|row| row.selected) {
        return None;
    }
    let text_reply = other
        .filter(|_| mode.contains(TermMode::BRACKETED_PASTE))
        .map(|row| TextReply::Claude(row.number as u8));
    let other_number = other.map(|row| row.number);
    let mut labels = Vec::new();
    let mut replies = Vec::new();
    for row in form.rows {
        if Some(row.number) == other_number || row.label == "Chat about this" {
            continue;
        }
        labels.push(row.label);
        replies.push(row.number.to_string());
    }
    if labels.is_empty() {
        return None;
    }
    Some((
        Fingerprint {
            context: form.context,
            program: program.into(),
            session_id: session_id.map(str::to_owned),
            mode,
        },
        form.question,
        labels,
        replies,
        text_reply,
    ))
}

pub(in crate::gpui_shell::terminal) fn text_entry(
    screen: &str,
    question: &str,
    other: u8,
    text: Option<&str>,
) -> bool {
    let Some(form) = form(screen) else { return false };
    if form.review
        || form.question != question
        || !form.context.last().is_some_and(|footer| footer.to_ascii_lowercase().contains("ctrl+g"))
    {
        return false;
    }
    let Some(row) = form.rows.iter().find(|row| row.number == usize::from(other) && row.selected)
    else {
        return false;
    };
    match text {
        None => matches!(row.label.as_str(), "Type something." | "Type something"),
        Some(text) => {
            // 长答案会横向滚动；只核对能容纳宽字符的短尾部，代次另行排除手动修改。
            let suffix: String = text
                .chars()
                .filter(|ch| !ch.is_whitespace())
                .rev()
                .take(16)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let visible: String = row.label.chars().filter(|ch| !ch.is_whitespace()).collect();
            !suffix.is_empty() && visible.ends_with(&suffix)
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PROMPT: &str = "────────\n← [ ] Theme [ ] Scope √ Submit →\n选择预览主题。\n> 1. Light\n  本地验收选项 Light\n  2. Dark\n  本地验收选项 Dark\n  3. Type something.\n────────\n  4. Chat about this\nEnter to select · Tab/Arrow keys to navigate · Esc to cancel";

    #[test]
    fn ordinary_choices_keep_their_digits_and_other_requires_an_empty_editor() {
        let (_, question, labels, replies, text) =
            describe(PROMPT, "claude", Some("s"), TermMode::BRACKETED_PASTE, true).unwrap();
        assert_eq!(question, "选择预览主题。");
        assert_eq!(labels, ["Light 本地验收选项 Light", "Dark 本地验收选项 Dark"]);
        assert_eq!(replies, ["1", "2"]);
        assert_eq!(text, Some(TextReply::Claude(3)));
        let editor = PROMPT
            .replace("> 1.", "  1.")
            .replace("  3.", "> 3.")
            .replace(" · Esc", " · ctrl+g to edit in Notepad · Esc");
        assert!(describe(&editor, "claude", Some("s"), TermMode::BRACKETED_PASTE, true).is_none());
        assert!(text_entry(&editor, &question, 3, None));
        assert!(text_entry(
            &editor.replace("Type something.", "自定义主题"),
            &question,
            3,
            Some("自定义主题")
        ));
        assert!(!text_entry(&editor, "另一题", 3, None));
        let long_text = "完整答案包含多段说明，横向滚动后只能看到末尾：保留当前范围并使用深色主题作为最终预览设置";
        let visible_tail: String =
            long_text.chars().rev().take(18).collect::<Vec<_>>().into_iter().rev().collect();
        assert!(text_entry(
            &editor.replace("Type something.", &visible_tail),
            &question,
            3,
            Some(long_text)
        ));
        assert!(
            describe(
                &PROMPT.replace("Light", "[ ] Light"),
                "claude",
                Some("s"),
                TermMode::empty(),
                true
            )
            .is_none()
        );
    }

    #[test]
    fn final_review_is_a_separate_single_use_request() {
        let screen = "Review your answers\n● 主题\n→ Light\nReady to submit your answers?\n> 1. Submit answers\n2. Cancel";
        let mut state = ConfirmationState::default();
        let request = state.capture(screen, "claude", Some("s"), TermMode::empty(), true).unwrap();
        assert_eq!(request.choices, ["Submit answers", "Cancel"]);
        assert_eq!(
            state.answer_choice(
                request.id,
                0,
                screen,
                "claude",
                Some("s"),
                TermMode::empty(),
                true
            ),
            Some(b"1".to_vec())
        );
        assert!(
            state
                .answer_choice(request.id, 0, screen, "claude", Some("s"), TermMode::empty(), true)
                .is_none()
        );
    }
}
