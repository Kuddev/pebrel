//! Local (Linux/macOS) and WSL tmux client discovery for cold-restart recovery.
use std::time::Duration;

use super::{CLIENT_FORMAT, Endpoint, ResumeTarget, valid_path};
use crate::runtime_exec::PaneExecContext;

const LOCAL_PROBE_TIMEOUT: Duration = Duration::from_secs(2);

/// Result of a bounded local/WSL tmux client probe.
/// Only `Detached` confirms the pane is no longer attached to tmux; timeouts,
/// spawn errors, and ambiguous outputs are `Inconclusive` so a previously
/// verified attachment is preserved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum LocalProbeOutcome {
    Attached(ResumeTarget),
    Detached,
    Inconclusive,
}

pub(crate) fn probe_local(
    context: &PaneExecContext,
    pane_id: u64,
    shell_pid: u32,
) -> LocalProbeOutcome {
    let wsl = context.wsl_distribution().is_some();
    if !crate::platform::CAPABILITIES.local_posix_probe && !wsl {
        return LocalProbeOutcome::Inconclusive;
    }
    let script = if wsl {
        let Some(process_id) = context.process_instance().filter(|id| {
            !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_:".contains(&b))
        }) else {
            return LocalProbeOutcome::Inconclusive;
        };
        wsl_probe_script(pane_id, process_id)
    } else {
        if shell_pid == 0 {
            return LocalProbeOutcome::Inconclusive;
        }
        unix_probe_script(shell_pid)
    };
    let Some(output) = context.probe_posix(&script, LOCAL_PROBE_TIMEOUT) else {
        return LocalProbeOutcome::Inconclusive;
    };
    parse_local_probe_outcome(&output)
}

fn unix_probe_script(shell_pid: u32) -> String {
    format!(
        "raw_tty=$(ps -p {shell_pid} -o tty= 2>/dev/null | tr -d '[:space:]')\n\
         case \"$raw_tty\" in ''|'?'|'??') exit 0;; /*) tty=\"$raw_tty\";; *) tty=\"/dev/$raw_tty\";; esac\n\
         {common}",
        common = common_tmux_query_script()
    )
}

fn wsl_probe_script(pane_id: u64, process_id: &str) -> String {
    format!(
        "tty=''\n\
         for proc in /proc/[0-9]*; do\n\
           [ -r \"$proc/environ\" ] || continue\n\
           env=$(tr '\\0' '\\n' < \"$proc/environ\" 2>/dev/null || true)\n\
           pid_val=$(printf '%s\\n' \"$env\" | sed -n 's/^PEBREL_PANE_ID=//p' | head -n 1)\n\
           [ -n \"$pid_val\" ] || pid_val=$(printf '%s\\n' \"$env\" | sed -n 's/^NEBULA_PANE_ID=//p' | head -n 1)\n\
           proc_val=$(printf '%s\\n' \"$env\" | sed -n 's/^PEBREL_PROCESS_ID=//p' | head -n 1)\n\
           [ \"$pid_val\" = '{pane_id}' ] && [ \"$proc_val\" = '{process_id}' ] || continue\n\
           link=$(readlink \"$proc/fd/0\" 2>/dev/null || true)\n\
           case \"$link\" in /dev/pts/*|/dev/tty*) \n\
             if [ -z \"$tty\" ]; then tty=\"$link\"; elif [ \"$tty\" != \"$link\" ]; then exit 0; fi;;\n\
           esac\n\
         done\n\
         [ -n \"$tty\" ] || exit 0\n\
         {common}",
        common = common_tmux_query_script()
    )
}

fn common_tmux_query_script() -> String {
    let discover = include_str!("discover.sh").trim_end();
    format!(
        "short=\"${{tty#/dev/}}\"\n\
         ps_out=$(ps -e -o tty= -o comm= 2>/dev/null) || exit 0\n\
         has_tmux=$(printf '%s\\n' \"$ps_out\" | awk -v t=\"$short\" -v full=\"$tty\" \
           '($1 == t || $1 == full) && ($2 == \"tmux\" || $2 == \"tmux:\" || $2 ~ /\\/tmux$/) {{ found=1; exit }} END {{ if (found) print \"1\" }}')\n\
         [ \"$has_tmux\" = \"1\" ] || {{ printf 'PEBREL_PROBE_DETACHED\\n'; exit 0; }}\n\
         printf 'PEBREL_LOCAL_TTY\\t%s\\n' \"$tty\"\n\
         if command -v tmux >/dev/null 2>&1; then\n\
           tmux -u list-clients -F '{CLIENT_FORMAT}' 2>/dev/null | while IFS= read -r row; do\n\
             printf 'PEBREL_DEFAULT\\t%s\\n' \"$row\"\n\
           done\n\
         fi\n\
         (\n\
         {discover}\n\
         ) | while IFS='\t' read -r exe sock; do\n\
           [ -n \"$exe\" ] && [ -n \"$sock\" ] || continue\n\
           printf 'PEBREL_ENDPOINT\\t%s\\t%s\\n' \"$exe\" \"$sock\"\n\
           \"$exe\" -u -S \"$sock\" list-clients -F '{CLIENT_FORMAT}' 2>/dev/null | while IFS= read -r row; do\n\
             printf 'PEBREL_CLIENT\\t%s\\n' \"$row\"\n\
           done\n\
         done\n"
    )
}

pub(crate) fn parse_local_probe_outcome(output: &str) -> LocalProbeOutcome {
    let mut tty: Option<&str> = None;
    let mut saw_detached = false;
    let mut default_rows = String::new();
    let mut endpoints: Vec<(Endpoint, String)> = Vec::new();
    let mut accept_client_rows = false;
    for line in output.lines() {
        let line = line.trim_end_matches('\r');
        if line == "PEBREL_PROBE_DETACHED" {
            saw_detached = true;
        } else if let Some(value) = line.strip_prefix("PEBREL_LOCAL_TTY\t") {
            if !valid_path(value) || !value.starts_with("/dev/") || tty.is_some() {
                return LocalProbeOutcome::Inconclusive;
            }
            tty = Some(value);
        } else if let Some(row) = line.strip_prefix("PEBREL_DEFAULT\t") {
            default_rows.push_str(row);
            default_rows.push('\n');
        } else if let Some(rest) = line.strip_prefix("PEBREL_ENDPOINT\t") {
            if let Some(endpoint) =
                Endpoint::parse(rest).into_iter().next().filter(Endpoint::is_valid_tmux_executable)
            {
                endpoints.push((endpoint, String::new()));
                accept_client_rows = true;
            } else {
                // Prevent subsequent client rows from attaching to the prior valid endpoint.
                accept_client_rows = false;
            }
        } else if let Some(row) = line.strip_prefix("PEBREL_CLIENT\t")
            && accept_client_rows
            && let Some((_, rows)) = endpoints.last_mut()
        {
            rows.push_str(row);
            rows.push('\n');
        }
    }
    let Some(tty) = tty else {
        return if saw_detached {
            LocalProbeOutcome::Detached
        } else {
            LocalProbeOutcome::Inconclusive
        };
    };
    if let Some(target) = ResumeTarget::parse(&default_rows, tty, &Endpoint::default()) {
        return LocalProbeOutcome::Attached(target);
    }
    let mut found = None;
    for (endpoint, rows) in endpoints {
        if let Some(target) = ResumeTarget::parse(&rows, tty, &endpoint) {
            if found.is_some() {
                return LocalProbeOutcome::Inconclusive;
            }
            found = Some(target);
        }
    }
    found.map_or(LocalProbeOutcome::Inconclusive, LocalProbeOutcome::Attached)
}

#[cfg(test)]
pub(crate) fn parse_local_probe(output: &str) -> Option<ResumeTarget> {
    match parse_local_probe_outcome(output) {
        LocalProbeOutcome::Attached(target) => Some(target),
        LocalProbeOutcome::Detached | LocalProbeOutcome::Inconclusive => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_or_unique_discovered_endpoint_and_rejects_ambiguity() {
        let default_output = "\
PEBREL_LOCAL_TTY\t/dev/pts/4\n\
PEBREL_DEFAULT\t/dev/pts/4\t$2\t100:200\t@1\t%3\n";
        let target = parse_local_probe(default_output).unwrap();
        assert_eq!(target.session, "$2");
        assert_eq!(target.pane, "%3");

        let discovered_output = "\
PEBREL_LOCAL_TTY\t/dev/ttys003\n\
PEBREL_ENDPOINT\t/opt/homebrew/bin/tmux\t/tmp/tmux-501/custom\n\
PEBREL_CLIENT\t/dev/ttys003\t$5\t300:400\t@2\t%9\n";
        let target = parse_local_probe(discovered_output).unwrap();
        assert_eq!(target.endpoint.executable, "/opt/homebrew/bin/tmux");
        assert_eq!(target.endpoint.socket, "/tmp/tmux-501/custom");
        assert_eq!(target.session, "$5");

        let ambiguous = "\
PEBREL_LOCAL_TTY\t/dev/pts/4\n\
PEBREL_ENDPOINT\t/usr/bin/tmux\t/tmp/tmux-1000/a\n\
PEBREL_CLIENT\t/dev/pts/4\t$1\t100:200\t@1\t%1\n\
PEBREL_ENDPOINT\t/usr/bin/tmux\t/tmp/tmux-1000/b\n\
PEBREL_CLIENT\t/dev/pts/4\t$2\t101:201\t@2\t%2\n";
        assert_eq!(parse_local_probe_outcome(ambiguous), LocalProbeOutcome::Inconclusive);
        assert!(parse_local_probe(ambiguous).is_none());

        assert_eq!(parse_local_probe_outcome(""), LocalProbeOutcome::Inconclusive);
        assert_eq!(
            parse_local_probe_outcome("PEBREL_PROBE_DETACHED\n"),
            LocalProbeOutcome::Detached
        );

        let untrusted_exec = "\
PEBREL_LOCAL_TTY\t/dev/pts/4\n\
PEBREL_ENDPOINT\t/tmp/evil.sh\t/tmp/tmux-1000/a\n\
PEBREL_CLIENT\t/dev/pts/4\t$1\t100:200\t@1\t%1\n";
        let endpoint = Endpoint { executable: "/tmp/evil.sh".into(), socket: "/tmp/sock".into() };
        assert!(!endpoint.is_valid_tmux_executable());
        assert_eq!(parse_local_probe_outcome(untrusted_exec), LocalProbeOutcome::Inconclusive);

        let valid_then_rejected_then_client = "\
PEBREL_LOCAL_TTY\t/dev/pts/4\n\
PEBREL_ENDPOINT\t/usr/bin/tmux\t/tmp/tmux-1000/good\n\
PEBREL_ENDPOINT\t/tmp/evil.sh\t/tmp/tmux-1000/bad\n\
PEBREL_CLIENT\t/dev/pts/4\t$9\t900:901\t@9\t%9\n";
        assert_eq!(
            parse_local_probe_outcome(valid_then_rejected_then_client),
            LocalProbeOutcome::Inconclusive
        );

        let script = common_tmux_query_script();
        assert!(
            script.contains("ps_out=$(ps -e -o tty= -o comm= 2>/dev/null) || exit 0"),
            "failed process query must exit without printing PEBREL_PROBE_DETACHED"
        );
    }
}
