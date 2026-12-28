//! Windows PTY command-line encoding and owned-shell refresh policy.

use super::{powershell_launch, resolved_default_shell};
use crate::tty::Options;
use crate::tty::Shell;
use std::borrow::Cow;

// Modified per stdlib implementation.
// https://github.com/rust-lang/rust/blob/6707bf0f59485cf054ac1095725df43220e4be20/library/std/src/sys/args/windows.rs#L174
fn push_escaped_arg(cmd: &mut String, arg: &str) {
    let arg_bytes = arg.as_bytes();
    let quote = arg_bytes.iter().any(|c| *c == b' ' || *c == b'\t') || arg_bytes.is_empty();
    if quote {
        cmd.push('"');
    }

    let mut backslashes: usize = 0;
    for x in arg.chars() {
        if x == '\\' {
            backslashes += 1;
        } else {
            if x == '"' {
                // Add n+1 backslashes to total 2n+1 before internal '"'.
                cmd.extend((0..=backslashes).map(|_| '\\'));
            }
            backslashes = 0;
        }
        cmd.push(x);
    }

    if quote {
        // Add n backslashes to total 2n before ending '"'.
        cmd.extend((0..backslashes).map(|_| '\\'));
        cmd.push('"');
    }
}

pub(super) fn resolve_launch_shell(config: &Options) -> Cow<'_, Shell> {
    match config.shell.as_ref() {
        // 命令 argv 保持原样；普通 shell 才刷新受应用管理的启动脚本。
        Some(shell) if !config.escape_args => {
            powershell_launch::refresh(shell).map_or(Cow::Borrowed(shell), Cow::Owned)
        },
        Some(shell) => Cow::Borrowed(shell),
        None => Cow::Owned(resolved_default_shell()),
    }
}

pub(super) fn cmdline(config: &Options, shell: &Shell) -> String {
    let mut cmd = String::new();
    push_escaped_arg(&mut cmd, &shell.program);

    // `cmd.exe /c` reparses the raw command tail and does not consume a normal
    // CRT argv vector. Escaping embedded quotes with backslashes corrupts the
    // quoting cmd expects for paths containing spaces. Preserve the final
    // command-text argument verbatim for the conventional /d /s /c form.
    let cmd_command_text = config.escape_args
        && shell.program.rsplit(['/', '\\']).next().is_some_and(|name| {
            name.eq_ignore_ascii_case("cmd.exe") || name.eq_ignore_ascii_case("cmd")
        })
        && shell.args.len() == 4
        && shell.args[0].eq_ignore_ascii_case("/d")
        && shell.args[1].eq_ignore_ascii_case("/s")
        && shell.args[2].eq_ignore_ascii_case("/c");

    for (index, arg) in shell.args.iter().enumerate() {
        cmd.push(' ');
        if cmd_command_text && index == 3 {
            cmd.push_str(arg);
        } else if config.escape_args || config.shell.is_none() {
            push_escaped_arg(&mut cmd, arg);
        } else {
            cmd.push_str(arg)
        }
    }
    cmd
}

#[cfg(test)]
mod tests {
    use super::super::powershell_integration_args;
    use super::*;
    use crate::tty::Shell;

    #[test]
    fn literal_argv_does_not_rewrite_a_managed_bootstrap_path() {
        let args = powershell_integration_args(
            vec!["-NoLogo".into()],
            &std::env::temp_dir().join("pebrel_prompt.ps1"),
        );
        let shell = Shell::new("powershell.exe".into(), args);
        assert!(super::powershell_launch::refresh(&shell).is_some());
        let mut expected = String::new();
        push_escaped_arg(&mut expected, shell.program());
        for arg in shell.args() {
            expected.push(' ');
            push_escaped_arg(&mut expected, arg);
        }
        let options = Options { shell: Some(shell), escape_args: true, ..Default::default() };
        assert_eq!(cmdline(&options, &resolve_launch_shell(&options)), expected);
    }

    #[test]
    fn test_escape() {
        let test_set = vec![
            // Basic cases - no escaping needed
            ("abc", "abc"),
            // Cases requiring quotes (space/tab)
            ("", "\"\""),
            (" ", "\" \""),
            ("ab c", "\"ab c\""),
            ("ab\tc", "\"ab\tc\""),
            // Cases with backslashes only (no spaces, no quotes) - no quotes added
            ("ab\\c", "ab\\c"),
            // Cases with quotes only (no spaces) - quotes escaped but no outer quotes
            ("ab\"c", "ab\\\"c"),
            ("\"", "\\\""),
            ("a\"b\"c", "a\\\"b\\\"c"),
            // Cases requiring both quotes and escaping (contains spaces)
            ("ab \"c", "\"ab \\\"c\""),
            ("a \"b\" c", "\"a \\\"b\\\" c\""),
            // Complex real-world cases
            ("C:\\Program Files\\", "\"C:\\Program Files\\\\\""),
            ("C:\\Program Files\\a.txt", "\"C:\\Program Files\\a.txt\""),
            (
                r#"sh -c "cd /home/user; ARG='abc' \""'${SHELL:-sh}" -i -c '"'echo hello'""#,
                r#""sh -c \"cd /home/user; ARG='abc' \\\"\"'${SHELL:-sh}\" -i -c '\"'echo hello'\"""#,
            ),
        ];

        for (input, expected) in test_set {
            let mut escaped_arg = String::new();
            push_escaped_arg(&mut escaped_arg, input);
            assert_eq!(escaped_arg, expected, "Failed for input: {}", input);
        }
    }

    #[test]
    fn test_cmdline() {
        let mut options = Options {
            shell: Some(Shell {
                program: "echo".to_string(),
                args: vec!["hello world".to_string()],
            }),
            working_directory: None,
            drain_on_exit: true,
            env: Default::default(),
            env_is_complete: false,
            escape_args: false,
        };
        assert_eq!(cmdline(&options, &resolve_launch_shell(&options)), "echo hello world");

        options.escape_args = true;
        assert_eq!(cmdline(&options, &resolve_launch_shell(&options)), "echo \"hello world\"");
    }

    #[test]
    fn literal_cmd_c_command_text_is_preserved_for_cmds_own_reparser() {
        let shell = Shell::new(
            "cmd.exe".into(),
            vec!["/d".into(), "/s".into(), "/c".into(), r#"""C:\work tree\100% 启动.cmd"""#.into()],
        );
        let options = Options { shell: Some(shell), escape_args: true, ..Default::default() };
        assert_eq!(
            cmdline(&options, &resolve_launch_shell(&options)),
            r#"cmd.exe /d /s /c ""C:\work tree\100% 启动.cmd"""#
        );
    }

    #[test]
    fn cmd_tail_exception_requires_exact_switches_and_one_command_string() {
        let encode = |program: &str, args: &[&str]| {
            let shell =
                Shell::new(program.into(), args.iter().map(|arg| arg.to_string()).collect());
            let options = Options { shell: Some(shell), escape_args: true, ..Default::default() };
            cmdline(&options, &resolve_launch_shell(&options))
        };
        let args = ["/D", "/S", "/C", "echo two words"];
        assert_eq!(
            encode(r"C:\Windows\CMD.EXE", &args),
            r"C:\Windows\CMD.EXE /D /S /C echo two words"
        );
        assert_eq!(encode("other.exe", &args), r#"other.exe /D /S /C "echo two words""#);
        assert_eq!(
            encode("cmd", &["/d", "/s", "/c", "echo", "two words"]),
            r#"cmd /d /s /c echo "two words""#
        );
        assert_eq!(encode("cmd", &["/d", "/s", "/k", "two words"]), r#"cmd /d /s /k "two words""#);
    }
}
