//! Formula content evidence, bounded plain-algebra checks, and bare-delimiter recovery.

/// Strict compact-equation fallback for delimiters whose surrounding context
/// may not yet identify an AI client. Requiring an equality plus an
/// arithmetic/exponent marker or a short implicit product avoids rendering
/// configuration prose such as `key=value`.
pub(super) fn looks_like_compact_equation(source: &str) -> bool {
    let source = compact_equation_source(source);
    source.contains('=')
        && plain_expression_complete(source)
        && (source
            .split_once('=')
            .is_some_and(|(left, right)| looks_like_implicit_product_equation(left, right))
            || compact_algebra(source))
}

pub(super) fn compact_equation_source(source: &str) -> &str {
    let source = source.trim();
    // Presentation commands do not change whether the following source is a
    // compact equation. Markdown renderers may leave this command inside bare
    // parentheses after consuming the original `\(` / `\)` delimiters.
    source.strip_prefix(r"\displaystyle").map(str::trim_start).unwrap_or(source)
}

/// Recognize compact equations whose multiplication signs are conventionally
/// omitted, such as `F=ma` and `PV=nRT`. Requiring short identifiers plus a
/// single-symbol or uppercase variable keeps configuration prose like
/// `key=value` outside the formula path.
pub(super) fn looks_like_implicit_product_equation(left: &str, right: &str) -> bool {
    fn compact_identifier(source: &str) -> Option<(usize, bool)> {
        let source = source.trim();
        let count = source.chars().count();
        if !(1..=3).contains(&count)
            || !source.chars().all(|character| character.is_ascii_alphabetic())
        {
            return None;
        }
        Some((count, source.chars().any(|character| character.is_ascii_uppercase())))
    }

    let Some((left_count, left_uppercase)) = compact_identifier(left) else {
        return false;
    };
    let Some((right_count, right_uppercase)) = compact_identifier(right) else {
        return false;
    };

    left_count == 1 || right_count == 1 || left_uppercase || right_uppercase
}

/// Commands that justify treating bare delimiters as math. Deliberately a
/// whitelist instead of "any `\` + letters": regex escapes (`\d`, `\w`), C
/// escapes and Windows paths all match the loose shape. Single-letter
/// commands are excluded wholesale by the caller-side length check baked in
/// here (every entry is ≥2 chars).
const KNOWN_TEX_COMMANDS: &[&str] = &[
    "alpha",
    "approx",
    "arccos",
    "arcsin",
    "arctan",
    "bar",
    "begin",
    "beta",
    "big",
    "bigg",
    "binom",
    "boldsymbol",
    "bullet",
    "cap",
    "cdot",
    "cdots",
    "chi",
    "circ",
    "cos",
    "cosh",
    "cot",
    "csc",
    "cup",
    "ddot",
    "ddots",
    "delta",
    "det",
    "dfrac",
    "div",
    "dot",
    "dots",
    "emptyset",
    "end",
    "epsilon",
    "equiv",
    "eta",
    "exists",
    "exp",
    "forall",
    "frac",
    "gamma",
    "gcd",
    "ge",
    "geq",
    "gg",
    "hat",
    "iff",
    "iiint",
    "iint",
    "implies",
    "in",
    "inf",
    "infty",
    "int",
    "iota",
    "kappa",
    "lambda",
    "land",
    "langle",
    "lceil",
    "ldots",
    "le",
    "left",
    "leftarrow",
    "leftrightarrow",
    "leq",
    "lfloor",
    "lg",
    "lim",
    "liminf",
    "limsup",
    "ll",
    "ln",
    "log",
    "lor",
    "mapsto",
    "mathbb",
    "mathbf",
    "mathcal",
    "mathfrak",
    "mathit",
    "mathrm",
    "mathsf",
    "max",
    "min",
    "mp",
    "mu",
    "nabla",
    "ne",
    "neg",
    "neq",
    "notin",
    "nu",
    "odot",
    "oint",
    "omega",
    "ominus",
    "operatorname",
    "oplus",
    "otimes",
    "overbrace",
    "overline",
    "partial",
    "phi",
    "pi",
    "pm",
    "prod",
    "propto",
    "psi",
    "qquad",
    "quad",
    "rangle",
    "rceil",
    "rfloor",
    "rho",
    "right",
    "rightarrow",
    "sec",
    "sigma",
    "sim",
    "simeq",
    "sin",
    "sinh",
    "sqrt",
    "subset",
    "subseteq",
    "sum",
    "sup",
    "supset",
    "supseteq",
    "tan",
    "tanh",
    "tau",
    "text",
    "textbf",
    "textit",
    "textrm",
    "theta",
    "tilde",
    "times",
    "to",
    "underbrace",
    "underline",
    "upsilon",
    "varepsilon",
    "varnothing",
    "varphi",
    "varpi",
    "varrho",
    "varsigma",
    "vartheta",
    "vec",
    "vert",
    "widehat",
    "widetilde",
    "xi",
    "zeta",
    "Big",
    "Bigg",
    "Delta",
    "Gamma",
    "Lambda",
    "Leftarrow",
    "Leftrightarrow",
    "Omega",
    "Phi",
    "Pi",
    "Psi",
    "Rightarrow",
    "Sigma",
    "Theta",
    "Upsilon",
    "Vert",
    "Xi",
];

/// Whether `source` contains at least one whitelisted TeX command. Bare
/// delimiters have no `\[` / `\(` intent statement backing them, so a real
/// math command is required as evidence before they may render.
pub(super) fn has_known_tex_command(source: &str) -> bool {
    let mut rest = source;
    while let Some(index) = rest.find('\\') {
        rest = &rest[index + 1..];
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        if end > 1 && KNOWN_TEX_COMMANDS.contains(&&rest[..end]) {
            return true;
        }
        rest = &rest[end..];
    }
    false
}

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
    !obviously_non_math(source)
        && (has_tex_command(source) || plain_expression_complete(source))
        && has_math_evidence(source, display)
}

/// Commands can contain literal braces, asymmetric `\left`/`\right` delimiters,
/// text and matrix separators. The existing TeX parser owns their grammar;
/// plain-algebra completeness must not reinterpret those constructs.
fn has_tex_command(source: &str) -> bool {
    source.as_bytes().windows(2).any(|pair| pair[0] == b'\\' && pair[1].is_ascii_alphabetic())
}

/// A cheap completeness boundary for source without TeX commands. A fixed
/// bracket stack avoids allocation and recursion; source extraction already
/// supplies the byte budget. Punctuation belongs to mathematical source too,
/// so `x^2,` and `y^2.` have the same completeness as `x^2` and `y^2`.
fn plain_expression_complete(source: &str) -> bool {
    let source = source.trim().trim_end_matches([',', '.', ';', ':']).trim_end();
    let Some(first) = source.chars().next() else {
        return false;
    };
    let last = source.chars().next_back().unwrap();
    if matches!(first, '*' | '/' | '=' | '<' | '>' | '^' | '_')
        || matches!(last, '+' | '-' | '*' | '/' | '=' | '<' | '>' | '^' | '_')
        || (matches!(first, '+' | '-') && source.chars().nth(1).is_none())
    {
        return false;
    }
    let mut stack = [0_u8; 256];
    let mut depth = 0;
    let mut escaped = false;
    let mut needs_operand = true;
    let mut previous = None;
    let mut arrow_tail = false;
    for (index, byte) in source.bytes().enumerate() {
        if arrow_tail {
            arrow_tail = false;
            previous = None;
            continue;
        }
        if escaped {
            escaped = false;
            needs_operand = false;
            previous = Some(byte);
            continue;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let closing = match byte {
            b'\\' => {
                escaped = true;
                continue;
            },
            b'(' => Some(b')'),
            b'[' => Some(b']'),
            b'{' => Some(b'}'),
            _ => None,
        };
        if let Some(closing) = closing {
            if depth == stack.len() {
                return false;
            }
            stack[depth] = closing;
            depth += 1;
            needs_operand = true;
        } else if matches!(byte, b')' | b']' | b'}') {
            if depth == 0 || stack[depth - 1] != byte || needs_operand {
                return false;
            }
            depth -= 1;
            needs_operand = false;
        } else if byte == b'-' && source.as_bytes().get(index + 1) == Some(&b'>') {
            // The native parser already normalizes the contiguous ASCII
            // arrow to `\to`. Whitespace-separated `- >` is not that token.
            if needs_operand {
                return false;
            }
            needs_operand = true;
            arrow_tail = true;
        } else if matches!(byte, b'+' | b'-' | b'*' | b'/' | b'^' | b'_' | b'=' | b'<' | b'>') {
            let unary = matches!(byte, b'+' | b'-');
            let relation_tail = byte == b'=' && matches!(previous, Some(b'=' | b'<' | b'>' | b'!'));
            if needs_operand && !unary && !relation_tail {
                return false;
            }
            needs_operand = true;
        } else if matches!(byte, b',' | b';' | b':') {
            if needs_operand {
                return false;
            }
            needs_operand = true;
        } else {
            needs_operand = false;
        }
        previous = Some(byte);
    }
    depth == 0 && !escaped && !needs_operand
}

fn known_function(source: &str) -> bool {
    ["sin", "cos", "tan", "log", "ln", "exp", "lim", "det", "max", "min"]
        .iter()
        .any(|name| source.eq_ignore_ascii_case(name))
}

/// Recognize a chain of compact operands, not a general expression language.
/// Ordinary identifiers stay out: arithmetic uses one-letter variables;
/// relations additionally admit short implicit products such as `mc` and
/// `nRT`. A script still has a one-letter/numeric operand, keeping `foo^bar`
/// literal. Grouping is consumed iteratively; TeX commands take the parser
/// route above instead of paying for a second TeX grammar here.
fn compact_algebra(source: &str) -> bool {
    let source = source.trim().trim_end_matches([',', '.', ';', ':']).trim_end();
    let bytes = source.as_bytes();
    let implicit_product = bytes.iter().any(|byte| matches!(byte, b'=' | b'<' | b'>'));
    let mut index = 0;
    let mut operand = true;
    let mut script = false;
    let mut function = false;
    let mut closed_group = false;
    let mut evidence = false;
    while let Some(&byte) = bytes.get(index) {
        if byte.is_ascii_whitespace() {
            index += 1;
            continue;
        }
        match byte {
            b'(' | b'[' | b'{' => {
                operand = true;
                function = false;
                closed_group = false;
                evidence = true;
                index += 1;
            },
            b')' | b']' | b'}' => {
                if operand {
                    return false;
                }
                operand = false;
                script = false;
                function = false;
                closed_group = true;
                index += 1;
            },
            b'-' if bytes.get(index + 1) == Some(&b'>') => {
                if operand {
                    return false;
                }
                operand = true;
                script = false;
                function = false;
                closed_group = false;
                evidence = true;
                index += 2;
            },
            b'+' | b'-' if operand => {
                evidence = true;
                index += 1;
            },
            b'+' | b'-' | b'*' | b'/' | b'^' | b'_' | b'=' | b'<' | b'>' | b'!' => {
                if operand {
                    return false;
                }
                // `!` is postfix unless it begins the relation `!=`.
                if byte == b'!' && bytes.get(index + 1) != Some(&b'=') {
                    index += 1;
                    evidence = true;
                    continue;
                }
                operand = true;
                script = matches!(byte, b'^' | b'_');
                function = false;
                closed_group = false;
                evidence = true;
                index += 1;
                if matches!(byte, b'=' | b'<' | b'>' | b'!') && bytes.get(index) == Some(&b'=') {
                    index += 1;
                }
            },
            _ if byte.is_ascii_alphanumeric() || byte == b'.' || !byte.is_ascii() => {
                if !operand && !function && !closed_group {
                    return false;
                }
                let start = index;
                let mut letters = 0;
                while let Some(&next) = bytes.get(index) {
                    if next.is_ascii() {
                        if !next.is_ascii_alphanumeric() && next != b'.' {
                            break;
                        }
                        letters += usize::from(next.is_ascii_alphabetic());
                        index += 1;
                    } else {
                        // Stay on the byte fast path for ordinary algebra;
                        // decode a Unicode variable only at its UTF-8 boundary.
                        let character = source[index..].chars().next().unwrap();
                        if !character.is_alphanumeric() {
                            break;
                        }
                        letters += usize::from(character.is_alphabetic());
                        index += character.len_utf8();
                    }
                }
                if index == start {
                    return false;
                }
                let token = &source[start..index];
                function = known_function(token);
                let limit = if implicit_product && !script { 3 } else { 1 };
                if (!function && letters > limit) || token == "." {
                    return false;
                }
                operand = false;
                script = false;
                closed_group = false;
                evidence |= function;
            },
            _ => return false,
        }
    }
    !operand && evidence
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
    if has_tex_command(source) || compact_algebra(source) {
        return true;
    }
    let mut chars = source.chars();
    let single_variable = chars.next().is_some_and(char::is_alphabetic) && chars.next().is_none();
    let script = source.find(['^', '_']).is_some_and(|index| {
        let (base, suffix) = source.split_at(index);
        let suffix = &suffix[1..];
        let base_qualifies = if lax { !base.trim().is_empty() } else { explicit_operand(base) };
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
    let known_function =
        source.split(|character: char| !character.is_alphabetic()).any(known_function);
    let function_application = source.find('(').is_some_and(|open| {
        let name = source[..open].trim();
        let arguments = source[open + 1..].strip_suffix(')').unwrap_or("").trim();
        name.chars().count() == 1 && name.chars().all(char::is_alphabetic) && !arguments.is_empty()
    });
    let parenthesized_variable = source
        .strip_prefix('(')
        .and_then(|source| source.strip_suffix(')'))
        .is_some_and(explicit_operand);
    let compact_operator = ['+', '-', '*', '/'].into_iter().any(|operator| {
        source.find(operator).is_some_and(|index| {
            let (left, right) = source.split_at(index);
            let right = &right[operator.len_utf8()..];
            explicit_operand(left) && explicit_operand(right)
        })
    });

    single_variable
        || structural
        || known_function
        || function_application
        || parenthesized_variable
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
        || operand.find('(').is_some_and(|open| {
            let name = operand[..open].trim();
            let arguments = operand[open + 1..].strip_suffix(')').unwrap_or("").trim();
            name.chars().count() == 1
                && name.chars().all(char::is_alphabetic)
                && !arguments.is_empty()
        })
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
