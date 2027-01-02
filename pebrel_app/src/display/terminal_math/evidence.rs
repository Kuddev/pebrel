//! Conservative mathematical evidence inside terminal delimiters.

use super::scan::{has_known_tex_command, looks_like_compact_equation};

/// Delimiters state intent, content supplies evidence.
///
/// The intent statement alone is not enough: a terminal is full of dollars that
/// are shell sigils, prompts and prices, so a scanner that accepts any non-empty
/// span turns `echo $HOME $USER` into a formula. Display blocks (`$$…$$`,
/// `\[…\]`) rarely occur outside real math, so lax evidence suffices; inline
/// `$…$` and `\(…\)` collide with currency, shell variables and BRE capture
/// groups, so their evidence must be structurally compact.
pub(super) fn standard_formula_source(source: &str, display: bool) -> bool {
    let source = source.trim();
    // 成对定界符中的数字与单字母都是公式；不能被货币字母白名单误伤。
    if source.parse::<f64>().is_ok_and(f64::is_finite)
        || source.chars().count() == 1 && source.chars().all(char::is_alphabetic)
        // 成对定界符中的短变量/乘积保留数学含义；HOME、PATH_0 等长名称仍是 shell 文本。
        || matches!(source.as_bytes(), [b'A'..=b'Z', b'A'..=b'Z'])
        || matches!(source.as_bytes(), [b'A'..=b'Z', b'_', tail @ ..]
            if matches!(tail, [b'0'..=b'9' | b'A'..=b'Z' | b'a'..=b'z'])
                || !tail.is_empty() && tail.iter().all(u8::is_ascii_digit))
    {
        return true;
    }
    !obviously_non_math(source) && has_math_evidence(source, display)
}

/// Terminal noise that must never render as math regardless of delimiter
/// strength: comments/URLs (`//`), Windows paths (`:\`), control bytes,
/// currency amounts, and ALL_CAPS shell variables.
pub(super) fn obviously_non_math(source: &str) -> bool {
    if source.is_empty()
        || source.contains("//")
        || source.contains(":\\")
        || source
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\t'))
    {
        return true;
    }

    // Currency and shell variables are the dominant terminal use of dollars.
    let currency = source.chars().all(|character| {
        character.is_ascii_digit()
            || character.is_ascii_whitespace()
            || ".,EURUSDCNYGBPJPY".contains(character)
    });
    let shell_identifier = source.chars().all(|character| {
        character.is_ascii_uppercase() || character.is_ascii_digit() || character == '_'
    });
    currency || (shell_identifier && source.chars().count() > 1)
}

/// At least one structural sign of mathematics. `lax` (display blocks) lifts
/// the compact-operand requirement on script bases so implicit products like
/// `mc^2` qualify; inline keeps it so `$foo^bar$` stays literal text.
pub(super) fn has_math_evidence(source: &str, lax: bool) -> bool {
    let chars: Vec<_> = source.chars().collect();
    let single_variable = chars.len() == 1 && chars[0].is_alphabetic();
    let tex_command = chars.windows(2).any(|pair| pair[0] == '\\' && pair[1].is_alphabetic());
    let explicit_set = source
        .strip_prefix(r"\{")
        .and_then(|body| body.strip_suffix(r"\}"))
        .is_some_and(|body| !body.trim().is_empty() && body.split(',').all(relation_operand));
    let script = source.find(['^', '_']).is_some_and(|index| {
        let (base, suffix) = source.split_at(index);
        let suffix = &suffix[1..];
        let base_qualifies = if lax {
            !base.trim().is_empty()
        } else {
            explicit_operand(base) || parenthesized_operand(base)
        };
        base_qualifies && !suffix.trim().is_empty()
    });
    let relation = ["<=", ">=", "!=", "==", "=", "<", ">"].into_iter().any(|operator| {
        source.find(operator).is_some_and(|index| {
            relation_operand(&source[..index])
                && relation_operand(&source[index + operator.len()..])
        })
    });
    // `n!` / `\binom` 的裸写法：阶乘是后缀运算符，本身就是数学证据。
    let factorial = source
        .trim_end()
        .strip_suffix('!')
        .is_some_and(|base| explicit_operand(base) || implicit_product_operand(base));
    let structural = script
        || relation
        || factorial
        || source.chars().any(|character| {
            matches!(
                character,
                '±' | '×'
                    | '÷'
                    | '√'
                    | '∑'
                    | '∏'
                    | '∫'
                    | '∞'
                    | '≈'
                    | '≠'
                    | '≤'
                    | '≥'
                    | '∂'
                    | '∇'
                    | '∈'
                    | '∉'
                    | '⊂'
                    | '⊆'
                    | '∪'
                    | '∩'
                    | '→'
                    | '↦'
            )
        });
    let known_function = source.split(|character: char| !character.is_alphabetic()).any(|word| {
        matches!(
            word.to_ascii_lowercase().as_str(),
            "sin" | "cos" | "tan" | "log" | "ln" | "exp" | "lim" | "det" | "max" | "min"
        )
    });
    let function_application = source.find('(').is_some_and(|open| {
        let name = source[..open].trim();
        let arguments = source[open + 1..].strip_suffix(')').unwrap_or("").trim();
        name.chars().count() == 1 && name.chars().all(char::is_alphabetic) && !arguments.is_empty()
    });
    let parenthesized_variable = source
        .strip_prefix('(')
        .and_then(|source| source.strip_suffix(')'))
        .or_else(|| source.strip_prefix('[').and_then(|source| source.strip_suffix(']')))
        .is_some_and(|body| body.split(',').all(explicit_operand));
    let compact_operator = !source.contains(['(', ')'])
        && ['+', '-', '*', '/'].into_iter().any(|operator| {
            source.find(operator).is_some_and(|index| {
                let (left, right) = source.split_at(index);
                let right = &right[operator.len_utf8()..];
                explicit_operand(left) && explicit_operand(right)
            })
        });

    single_variable
        || tex_command
        || explicit_set
        || structural
        || known_function
        || function_application
        || parenthesized_variable
        || parenthesized_operand(source)
        || compact_operator
}

/// A single mathematical operand: one variable at most, optionally scripted.
/// Multi-letter runs are rejected so `$foo^bar$` and `key=value` stay text.
pub(super) fn explicit_operand(operand: &str) -> bool {
    let operand = operand.trim().trim_matches(['(', ')', '[', ']', '{', '}']);
    if operand.is_empty() || operand.contains(char::is_whitespace) {
        return false;
    }
    let alphabetic = operand.chars().filter(|character| character.is_alphabetic()).count();
    alphabetic <= 1
        && operand.chars().all(|character| {
            character.is_alphanumeric() || matches!(character, '.' | ',' | '\\' | '^' | '_')
        })
}

/// Physics writes products without a multiplication sign: `mc^2`, `nRT`, `ma`.
/// [`explicit_operand`] caps identifiers at one letter and therefore rejects
/// every one of them, which is why `$E=mc^2$` used to stay literal. Allow up to
/// three letters here — still no whitespace and no punctuation beyond scripts,
/// so `PATH=/tmp` (slash), `key=value` (five letters) and `npm install`
/// (whitespace) remain outside the formula path.
pub(super) fn implicit_product_operand(operand: &str) -> bool {
    let operand = operand.trim().trim_matches(['(', ')', '[', ']', '{', '}']);
    if operand.is_empty() || operand.contains(char::is_whitespace) {
        return false;
    }
    let alphabetic = operand.chars().filter(|character| character.is_alphabetic()).count();
    (1..=3).contains(&alphabetic)
        && operand
            .chars()
            .all(|character| character.is_alphanumeric() || matches!(character, '^' | '_' | '.'))
}

/// A relation may also be applied to a function call (`f(x)=0`) or to an
/// implicit product (`E=mc^2`), neither of which is a single operand.
pub(super) fn relation_operand(operand: &str) -> bool {
    let operand = operand.trim();
    explicit_operand(operand)
        || implicit_product_operand(operand)
        || parenthesized_operand(operand)
        || operand.contains(['+', '-'])
            && operand
                .trim_start_matches(['+', '-'])
                .split(['+', '-'])
                .all(|term| explicit_operand(term) || implicit_product_operand(term))
        || operand.find('(').is_some_and(|open| {
            let name = operand[..open].trim();
            let arguments = operand[open + 1..].strip_suffix(')').unwrap_or("").trim();
            name.chars().count() == 1
                && name.chars().all(char::is_alphabetic)
                && !arguments.is_empty()
        })
}

fn parenthesized_operand(source: &str) -> bool {
    source.contains('(') && compact_expression(source, 0)
}

/// 只识别有界的紧凑算术形状，不让括号把命令名、路径或任意 prose 变成公式。
fn compact_expression(source: &str, depth: usize) -> bool {
    let source = source.trim().trim_start_matches(['+', '-']).trim_start();
    if depth >= 8 || source.is_empty() {
        return false;
    }
    let mut nesting = 0usize;
    let mut group = None;
    let mut first_open = None;
    for (index, character) in source.char_indices() {
        match character {
            '(' => {
                if nesting == 0 && first_open.is_none() {
                    first_open = Some(index);
                }
                nesting += 1;
                if nesting + depth >= 8 {
                    return false;
                }
            },
            ')' => {
                let Some(next) = nesting.checked_sub(1) else { return false };
                nesting = next;
                if nesting == 0 && group.is_none() {
                    group = first_open.map(|open| (open, index));
                }
            },
            '+' | '-' | '*' | '/' if nesting == 0 && index > 0 => {
                return compact_expression(&source[..index], depth + 1)
                    && compact_expression(&source[index + 1..], depth + 1);
            },
            _ => {},
        }
    }
    if nesting != 0 {
        return false;
    }
    if let Some((open, close)) = group {
        let prefix = source[..open].trim();
        let suffix = source[close + 1..].trim();
        (prefix.is_empty() || explicit_operand(prefix) || implicit_product_operand(prefix))
            && compact_expression(&source[open + 1..close], depth + 1)
            && (suffix.is_empty() || compact_expression(suffix, depth + 1))
    } else {
        explicit_operand(source) || implicit_product_operand(source)
    }
}

/// A bare bracket or parenthesis has no explicit TeX intent after Markdown has
/// consumed the delimiter backslashes. Recover it only when the remaining
/// source still carries TeX/equation evidence, and never reinterpret a Windows
/// path as a formula merely because it contains a whitelisted command name.
///
/// Bare delimiters answer to both layers: the standard evidence above, plus
/// their own stricter requirement of a known command or a compact equation.
pub(super) fn bare_formula_source(source: &str, display: bool) -> bool {
    standard_formula_source(source, display)
        && !source.contains(":\\")
        && (has_known_tex_command(source) || looks_like_compact_equation(source))
}
