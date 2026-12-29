# Print an optspec for argparse to handle cmd's options that are independent of any subcommand.
function __fish_pebrel_global_optspecs
	string join \n print-events ref-test embed= gpui launched-at-login new-instance config-file= q v daemon working-directory= shell= hold e/command= T/title= class= o/option= h/help V/version
end

function __fish_pebrel_needs_command
	# Figure out if the current invocation already has a command.
	set -l cmd (commandline -opc)
	set -e cmd[1]
	argparse -s (__fish_pebrel_global_optspecs) -- $cmd 2>/dev/null
	or return
	if set -q argv[1]
		# Also print the command, so this can be used to figure out what it is.
		echo $argv[1]
		return 1
	end
	return 0
end

function __fish_pebrel_using_subcommand
	set -l cmd (__fish_pebrel_needs_command)
	test -z "$cmd"
	and return 1
	contains -- $cmd[1] $argv
end

complete -c pebrel -n "__fish_pebrel_needs_command" -l embed -d 'X11 window ID to embed Pebrel within (decimal or hexadecimal with "0x" prefix)' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -l config-file -d 'Specify an alternative configuration file.' -r -F
complete -c pebrel -n "__fish_pebrel_needs_command" -l working-directory -d 'Start the shell in the specified working directory' -r -F
complete -c pebrel -n "__fish_pebrel_needs_command" -l shell -d 'Start a detected shell or an imported terminal profile by its settings id' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -s e -l command -d 'Command and args to execute (must be last argument)' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -s T -l title -d 'Defines the window title [default: Pebrel]' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -l class -d 'Defines window class/app_id on X11/Wayland [default: Pebrel]' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -s o -l option -d 'Override configuration file options [example: \'cursor.style="Beam"\']' -r
complete -c pebrel -n "__fish_pebrel_needs_command" -l print-events -d 'Print all events to STDOUT'
complete -c pebrel -n "__fish_pebrel_needs_command" -l ref-test -d 'Generates ref test'
complete -c pebrel -n "__fish_pebrel_needs_command" -l gpui -d 'Launch the GPUI UI shell as the main window'
complete -c pebrel -n "__fish_pebrel_needs_command" -l launched-at-login -d 'Identify a launch from the per-user login item'
complete -c pebrel -n "__fish_pebrel_needs_command" -l new-instance -d 'Start a separate GPUI process with a fresh, unsaved workspace'
complete -c pebrel -n "__fish_pebrel_needs_command" -s q -d 'Reduces the level of verbosity (the min level is -qq)'
complete -c pebrel -n "__fish_pebrel_needs_command" -s v -d 'Increases the level of verbosity (the max level is -vvv)'
complete -c pebrel -n "__fish_pebrel_needs_command" -l daemon -d 'Do not spawn an initial window'
complete -c pebrel -n "__fish_pebrel_needs_command" -l hold -d 'Remain open after child process exit'
complete -c pebrel -n "__fish_pebrel_needs_command" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_needs_command" -s V -l version -d 'Print version'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "session"
complete -c pebrel -n "__fish_pebrel_needs_command" -a "predict" -d 'Start a native AI agent with process-local Pebrel prompt predictions'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "view" -d 'Render Markdown, JSON tables, or Git progress in the current terminal'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "ctl" -d 'Agent-oriented terminal control: split panes, run commands, start Codex/Claude, send prompts, wait for state changes, and read verified terminal output'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "env" -d 'Report this pane\'s terminal identity, the control-plane path, and every command available to it. Answers even with no runtime reachable, so an agent can always discover what it has instead of guessing'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "window" -d 'Control terminal windows'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "tab" -d 'Control tabs within one terminal window'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "pane" -d 'Inspect and drive terminal panes: list, read, send, paste, wait, and change layout'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "agent" -d 'Inspect and drive the AI agents running in panes: list, send, read, wait'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "migrate" -d 'Migrate the configuration file'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "config" -d 'Validate or create the Pebrel configuration'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "plugin" -d 'Check or invoke a local plugin package without starting a GUI or plugin daemon'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "theme" -d 'Export, verify, or import a portable ZIP theme package'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "notify-test" -d 'Test system notification (toast) delivery'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "prepare-wsl-hooks" -d 'Prepare the selected guest before the PowerShell integration enters WSL'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "setup-ai" -d 'Install (or --remove) AI hooks plus the Pebrel Runtime Skill for Codex and Claude Code'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "ssh" -d 'SSH with Pebrel shell integration bootstrapped on the remote host, so tab icons / spinner / cwd track the program running over the connection (claude, vim, cargo…). All arguments are forwarded to the system `ssh`'
complete -c pebrel -n "__fish_pebrel_needs_command" -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and not __fish_seen_subcommand_from list watch help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and not __fish_seen_subcommand_from list watch help" -f -a "list" -d 'List surviving local pane IDs, even while the GUI is offline'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and not __fish_seen_subcommand_from list watch help" -f -a "watch" -d 'Follow a live pane as JSON lines, without taking over the keyboard'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and not __fish_seen_subcommand_from list watch help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from watch" -l once
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from watch" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from help" -f -a "list" -d 'List surviving local pane IDs, even while the GUI is offline'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from help" -f -a "watch" -d 'Follow a live pane as JSON lines, without taking over the keyboard'
complete -c pebrel -n "__fish_pebrel_using_subcommand session; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand predict" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand view" -l type -d 'Native renderer: Markdown, JSON/NDJSON table, or Git progress' -r -f -a "markdown\t''
table\t''
git\t''"
complete -c pebrel -n "__fish_pebrel_using_subcommand view" -l native -d 'Force native output, for a compatible remote terminal'
complete -c pebrel -n "__fish_pebrel_using_subcommand view" -l plain -d 'Print original text instead of the native view protocol'
complete -c pebrel -n "__fish_pebrel_using_subcommand view" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "describe" -d 'Describe the protocol version, runtime version, and available capabilities'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "snapshot" -d 'Read the authoritative window, tab, pane, and task-state projection'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "screenshot" -d 'Capture a native Pebrel window as a PNG. The CLI creates a new file, never overwrites'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "shot" -d 'Capture a native Pebrel window as a PNG. The CLI creates a new file, never overwrites'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "orchestrate" -d 'Execute one typed multi-step terminal workflow in a single Runtime request'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "request" -d 'Send one JSON Runtime request from stdin or a file. Prefer stdin for secrets'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agents" -d 'List only panes Pebrel recognizes as AI agents, with semantic state and session identity'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-start" -d 'Start a verified AI CLI in a new terminal tab and assign a stable name'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-fork" -d 'Create an isolated Git worktree, then start a named AI CLI in that checkout'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-get" -d 'Resolve one managed agent by stable id or active name'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-prompt" -d 'Send one plain-text prompt to a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-paste" -d 'Paste one bounded UTF-8 block into a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-read" -d 'Read the terminal-buffer tail owned by a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "agent-wait" -d 'Wait for the same managed-agent generation to reach a semantic state'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "subscribe" -d 'Stream state snapshots whenever their semantic content changes'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "new-window" -d 'Create and focus a new terminal window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "close-window" -d 'Close an idle window. Omitting --window targets the uniquely resolved window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "focus" -d 'Focus a window or one of its panes'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "new-tab" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "close-tab" -d 'Close an idle tab by its zero-based index'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "rename-tab" -d 'Set a tab\'s custom name. An empty value restores the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "color-tab" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "move-tab" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "split" -d 'Split the focused pane in the target window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "close-pane" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "notify-pane" -d 'Notify the user about a pane with the built-in bell flash/sound and a toast'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "zoom-pane" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "resize-pane" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "prompt" -d 'Send one plain-text prompt to a pane, optionally submitting it with Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "paste" -d 'Paste one bounded UTF-8 block into a pane using bracketed-paste mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "read" -d 'Read the latest logical lines from a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "procs" -d 'List the real local process tree rooted at a pane\'s PTY shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "send-key" -d 'Send a restricted named control key using the pane\'s active terminal mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "run" -d 'Run one shell command and return its real OSC 133 exit status'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "exec-pane" -d 'Execute argv as an independent non-TTY child and capture stdout/stderr separately'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "wait" -d 'Wait until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and not __fish_seen_subcommand_from describe snapshot screenshot shot orchestrate request agents agent-start agent-fork agent-get agent-prompt agent-paste agent-read agent-wait subscribe new-window close-window focus new-tab close-tab rename-tab color-tab move-tab split close-pane notify-pane zoom-pane resize-pane prompt paste read procs send-key run exec-pane wait help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from describe" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from describe" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from describe" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from snapshot" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from snapshot" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from snapshot" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l window -d 'Required if more than one window is open' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -s o -l output -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l before -d 'Compare with this earlier local screenshot, left to right' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l highlight -d 'Print a numbered release entry on the image (one-based, implies --promo)' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l promo -d 'Add a branded background and version label around the real pixels'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l changes -d 'Include this build\'s release entries in the JSON receipt'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l english -d 'Use the English release notes instead of Simplified Chinese'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from screenshot" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l window -d 'Required if more than one window is open' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -s o -l output -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l before -d 'Compare with this earlier local screenshot, left to right' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l highlight -d 'Print a numbered release entry on the image (one-based, implies --promo)' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l promo -d 'Add a branded background and version label around the real pixels'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l changes -d 'Include this build\'s release entries in the JSON receipt'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l english -d 'Use the English release notes instead of Simplified Chinese'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from shot" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from orchestrate" -l spec -d 'Inline UTF-8 JSON object containing steps and on_error' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from orchestrate" -l file -d 'Read the UTF-8 workflow JSON object from a file' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from orchestrate" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from orchestrate" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from orchestrate" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from request" -l file -d 'Read the request body from a UTF-8 JSON file' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from request" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from request" -l stdin -d 'Read a UTF-8 JSON object containing method and params through EOF'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from request" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from request" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agents" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agents" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agents" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agents" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l name -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l kind -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l cwd -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l resume-session-id -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-start" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l source-pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l source-cwd -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l name -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l kind -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l resume-session-id -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l branch -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l base -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l path -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l allow-dirty-source
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-fork" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-get" -l agent -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-get" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-get" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-get" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-get" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l agent -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l text -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l no-submit
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-prompt" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l agent -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l text -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l no-submit
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-paste" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -l agent -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -l lines -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-read" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l agent -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l state -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l after-seq -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from agent-wait" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from subscribe" -l since -d 'Resume after this revision; the current snapshot is sent when newer' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from subscribe" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from subscribe" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from subscribe" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-window" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-window" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-window" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-window" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-window" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-window" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-window" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from focus" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from focus" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from focus" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from focus" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from focus" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -l window -d 'Target window; omitted uses the window policy (most recently active by default)' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -l cwd -d 'Working directory for the new terminal (relative to this CLI process)' -r -f -a "(__fish_complete_directories)"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -l shell -d 'Shell id from the settings, for example bash or wsl:Ubuntu' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -s e -l command -d 'Program and arguments to execute directly; must be the last option' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from new-tab" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-tab" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-tab" -l tab -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-tab" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-tab" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-tab" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -l tab -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -l name -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from rename-tab" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -l tab -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -l color -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from color-tab" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -l tab -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -l to -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from move-tab" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -l pane -d 'Split this pane instead of the currently focused pane' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -l direction -r -f -a "right\t'Create the new pane to the right of the focused pane'
down\t'Create the new pane below the focused pane'"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from split" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-pane" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-pane" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-pane" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-pane" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from close-pane" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l title -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l message -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from notify-pane" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -l zoomed -r -f -a "true\t''
false\t''"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from zoom-pane" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -l ratio -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from resize-pane" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l text -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l wait -d 'After sending, wait until the pane reaches this task state' -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l no-submit -d 'Write the text without appending Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from prompt" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l text -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l wait -d 'After submitting, wait until the pane reaches this task state' -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l no-submit -d 'Paste the block without appending Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from paste" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -l lines -d 'Number of logical terminal rows to read from the buffer tail' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from read" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from procs" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from procs" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from procs" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from procs" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from procs" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l key -d 'Named key: escape, enter, arrows, navigation, f1-f12, or a-z with --control' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l repeat -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l shift
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l alt
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l control
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from send-key" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l command -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l no-wait -d 'Submit the command and return its run id without waiting for completion'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from run" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -l max-output-bytes -d 'Maximum bytes retained from each stream. Both streams are always fully drained' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from exec-pane" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l pane -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l state -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l after-seq -d 'Require the pane\'s state_change_seq to advance past this value. Pass the value observed before sending work so an already-settled pane does not satisfy the wait immediately' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l timeout-ms -d 'Maximum time to wait for a command response' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -l pretty -d 'Pretty-print one-shot JSON responses. Streaming subscriptions stay JSON Lines'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from wait" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "describe" -d 'Describe the protocol version, runtime version, and available capabilities'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "snapshot" -d 'Read the authoritative window, tab, pane, and task-state projection'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "screenshot" -d 'Capture a native Pebrel window as a PNG. The CLI creates a new file, never overwrites'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "orchestrate" -d 'Execute one typed multi-step terminal workflow in a single Runtime request'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "request" -d 'Send one JSON Runtime request from stdin or a file. Prefer stdin for secrets'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agents" -d 'List only panes Pebrel recognizes as AI agents, with semantic state and session identity'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-start" -d 'Start a verified AI CLI in a new terminal tab and assign a stable name'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-fork" -d 'Create an isolated Git worktree, then start a named AI CLI in that checkout'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-get" -d 'Resolve one managed agent by stable id or active name'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-prompt" -d 'Send one plain-text prompt to a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-paste" -d 'Paste one bounded UTF-8 block into a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-read" -d 'Read the terminal-buffer tail owned by a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "agent-wait" -d 'Wait for the same managed-agent generation to reach a semantic state'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "subscribe" -d 'Stream state snapshots whenever their semantic content changes'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "new-window" -d 'Create and focus a new terminal window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "close-window" -d 'Close an idle window. Omitting --window targets the uniquely resolved window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "focus" -d 'Focus a window or one of its panes'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "new-tab" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "close-tab" -d 'Close an idle tab by its zero-based index'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "rename-tab" -d 'Set a tab\'s custom name. An empty value restores the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "color-tab" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "move-tab" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "split" -d 'Split the focused pane in the target window'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "close-pane" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "notify-pane" -d 'Notify the user about a pane with the built-in bell flash/sound and a toast'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "zoom-pane" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "resize-pane" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "prompt" -d 'Send one plain-text prompt to a pane, optionally submitting it with Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "paste" -d 'Paste one bounded UTF-8 block into a pane using bracketed-paste mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "read" -d 'Read the latest logical lines from a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "procs" -d 'List the real local process tree rooted at a pane\'s PTY shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "send-key" -d 'Send a restricted named control key using the pane\'s active terminal mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "run" -d 'Run one shell command and return its real OSC 133 exit status'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "exec-pane" -d 'Execute argv as an independent non-TTY child and capture stdout/stderr separately'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "wait" -d 'Wait until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand ctl; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand env" -l timeout-ms -d 'Maximum time to wait for the runtime probe. The environment half of the answer is reported regardless' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand env" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand env" -l brief -d 'Show caller identity and runtime availability without the command catalog'
complete -c pebrel -n "__fish_pebrel_using_subcommand env" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and not __fish_seen_subcommand_from close help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and not __fish_seen_subcommand_from close help" -f -a "close" -d 'Close an idle window. Busy panes require confirmation in the GUI instead'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and not __fish_seen_subcommand_from close help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and __fish_seen_subcommand_from close" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and __fish_seen_subcommand_from close" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and __fish_seen_subcommand_from close" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and __fish_seen_subcommand_from help" -f -a "close" -d 'Close an idle window. Busy panes require confirmation in the GUI instead'
complete -c pebrel -n "__fish_pebrel_using_subcommand window; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "new" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "close" -d 'Close an idle tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "rename" -d 'Set a tab\'s custom name. Pass an empty name to restore the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "color" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "move" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and not __fish_seen_subcommand_from new close rename color move help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -l window -d 'Target window; omitted uses the window policy (most recently active by default)' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -l cwd -d 'Working directory for the new terminal (relative to this CLI process)' -r -f -a "(__fish_complete_directories)"
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -l shell -d 'Shell id from the settings, for example bash or wsl:Ubuntu' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -s e -l command -d 'Program and arguments to execute directly; must be the last option' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from new" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from close" -l window -d 'Window containing the tab' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from close" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from close" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from close" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from rename" -l window -d 'Window containing the tab' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from rename" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from rename" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from rename" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from color" -l window -d 'Window containing the tab' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from color" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from color" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from color" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from move" -l window -d 'Window containing the tab' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from move" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from move" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from move" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "new" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "close" -d 'Close an idle tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "rename" -d 'Set a tab\'s custom name. Pass an empty name to restore the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "color" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "move" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand tab; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "list" -d 'List every pane with its id, task state, cwd, and Git branch'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "read" -d 'Read the tail of a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "send" -d 'Write one line into a pane, submitting it with Enter by default'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "paste" -d 'Paste bounded UTF-8 text as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "wait" -d 'Block until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "exec" -d 'Execute an argv vector as an independent non-TTY child and capture both streams'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "close" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "zoom" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "resize" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and not __fish_seen_subcommand_from list read send paste wait exec close zoom resize help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from list" -l window -d 'Restrict the listing to one window' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from list" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from list" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from read" -l lines -d 'Logical terminal rows to read from the buffer tail' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from read" -l window -d 'Disambiguate the pane when several windows are open' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from read" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from read" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from read" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l wait-timeout-ms -d 'Ceiling for `--wait`' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l no-submit -d 'Write the text without pressing Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l wait -d 'After submitting, block until the pane settles again. The baseline comes from the submission response, so a pane that was already idle cannot satisfy the wait immediately. Meaningless without submission, so it conflicts with `--no-submit` rather than silently doing nothing'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from send" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l from-file -d 'Read the paste payload from a UTF-8 file' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l wait-timeout-ms -d 'Ceiling for `--wait`' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l stdin -d 'Read the paste payload from standard input'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l no-submit -d 'Paste the block without pressing Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l wait -d 'After submitting, block until the pane settles again'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from paste" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -l state -d 'The state to wait for. `settled` covers finished, failed, and waiting-input, which is what "the work is over" usually means' -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -l after-seq -d 'Require the pane\'s `state_change_seq` to advance past this value. Pass the counter observed *before* dispatching work, otherwise a pane that is already settled satisfies the wait immediately' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from wait" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from exec" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from exec" -l max-output-bytes -d 'Maximum bytes retained from each stream. Both streams are always fully drained' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from exec" -l timeout-ms -d 'Child-process timeout' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from exec" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from exec" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from close" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from close" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from close" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from close" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from zoom" -l zoomed -d 'Desired zoom state. Requiring the value keeps the command idempotent' -r -f -a "true\t''
false\t''"
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from zoom" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from zoom" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from zoom" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from zoom" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from resize" -l window -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from resize" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from resize" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from resize" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "list" -d 'List every pane with its id, task state, cwd, and Git branch'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "read" -d 'Read the tail of a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "send" -d 'Write one line into a pane, submitting it with Enter by default'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "paste" -d 'Paste bounded UTF-8 text as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "wait" -d 'Block until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "exec" -d 'Execute an argv vector as an independent non-TTY child and capture both streams'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "close" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "zoom" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "resize" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand pane; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "list" -d 'List the panes running an AI CLI, with session identity and generation'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "send" -d 'Hand one task to an agent and submit it'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "delegate" -d 'Delegate one task and route the Agent\'s final answer back to this Agent pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "paste" -d 'Paste bounded UTF-8 text into an agent as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "read" -d 'Read the tail of what an agent printed'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "wait" -d 'Block until an agent\'s turn ends'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and not __fish_seen_subcommand_from list send delegate paste read wait help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from list" -l window -d 'Restrict the listing to one window' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from list" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from list" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l wait-timeout-ms -d 'Ceiling for `--wait`' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l generation -d 'Refuse the send unless the agent is still this generation' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l no-submit -d 'Write the task without submitting it'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l wait -d 'After submitting, block until the turn ends. The baseline comes from the submission response, so an idle agent cannot satisfy the wait immediately. Conflicts with `--no-submit`, which never starts a turn'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from send" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from delegate" -l generation -d 'Refuse the delegation unless the target is still this generation' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from delegate" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from delegate" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from delegate" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l from-file -d 'Read the paste payload from a UTF-8 file' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l wait-timeout-ms -d 'Ceiling for `--wait`' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l generation -d 'Refuse the paste unless the agent is still this generation' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l stdin -d 'Read the paste payload from standard input'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l no-submit -d 'Paste the block without submitting it'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l wait -d 'After submitting, block until the turn ends'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from paste" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from read" -l lines -d 'Logical terminal rows to read from the buffer tail' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from read" -l generation -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from read" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from read" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from read" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -l state -d 'The state to wait for' -r -f -a "idle\t''
running\t''
waiting-input\t''
attention\t''
finished\t''
failed\t''
settled\t'Any non-running terminal state'"
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -l after-seq -d 'Require the agent\'s `state_change_seq` to advance past this value. Pass the counter observed *before* dispatching work, otherwise an agent that is already idle satisfies the wait immediately' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -l generation -d 'Pin the wait to one generation. Without it, the currently active generation is resolved first, so a session that was replaced in the meantime fails loudly instead of being waited on by mistake' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -l pretty -d 'Pretty-print the JSON response. Output is JSON either way'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from wait" -s h -l help -d 'Print help (see more with \'--help\')'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "list" -d 'List the panes running an AI CLI, with session identity and generation'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "send" -d 'Hand one task to an agent and submit it'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "delegate" -d 'Delegate one task and route the Agent\'s final answer back to this Agent pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "paste" -d 'Paste bounded UTF-8 text into an agent as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "read" -d 'Read the tail of what an agent printed'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "wait" -d 'Block until an agent\'s turn ends'
complete -c pebrel -n "__fish_pebrel_using_subcommand agent; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -s c -l config-file -d 'Path to the configuration file' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -s d -l dry-run -d 'Only output TOML config to STDOUT'
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -s i -l skip-imports -d 'Do not recurse over imports'
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -l skip-renames -d 'Do not move renamed fields to their new location'
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -s s -l silent -d 'Do not output to STDOUT'
complete -c pebrel -n "__fish_pebrel_using_subcommand migrate" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and not __fish_seen_subcommand_from check init help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and not __fish_seen_subcommand_from check init help" -f -a "check" -d 'Validate a Luau, TOML, or YAML configuration without opening the GUI'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and not __fish_seen_subcommand_from check init help" -f -a "init" -d 'Create an annotated Luau configuration template'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and not __fish_seen_subcommand_from check init help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from check" -l config-file -d 'Configuration file to validate; otherwise use normal discovery' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from check" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from init" -l config-file -d 'Luau configuration path; otherwise use the platform user config directory' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from init" -l language -d 'Comment language for the generated template' -r -f -a "system\t''
zh-CN\t''
en-US\t''"
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from init" -l force -d 'Back up and replace an existing configuration'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from init" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from help" -f -a "check" -d 'Validate a Luau, TOML, or YAML configuration without opening the GUI'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from help" -f -a "init" -d 'Create an annotated Luau configuration template'
complete -c pebrel -n "__fish_pebrel_using_subcommand config; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "check" -d 'Validate package metadata and entry paths without executing Luau'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "run" -d 'Invoke one declared native or Luau command; no resident plugin is started'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "install" -d 'Copy a package into the plugin library and record the grants given here'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "list" -d 'List installed plugins, their grants and theme commands'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "enable" -d 'Let an installed plugin run again'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "disable" -d 'Stop an installed plugin from running; its files and themes stay'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "uninstall" -d 'Remove an installed plugin. Themes it added stay in the theme library'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and not __fish_seen_subcommand_from check run install list enable disable uninstall help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from check" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from check" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from run" -l args -d 'JSON object overriding this command\'s default parameters' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from run" -l timeout-ms -r
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from run" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from run" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from install" -l grant -d 'Grant a capability the manifest requests: `theme-library`' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from install" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from install" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from list" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from list" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from enable" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from enable" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from disable" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from disable" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from uninstall" -l pretty -d 'Pretty-print the JSON result'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from uninstall" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "check" -d 'Validate package metadata and entry paths without executing Luau'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "run" -d 'Invoke one declared native or Luau command; no resident plugin is started'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "install" -d 'Copy a package into the plugin library and record the grants given here'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "list" -d 'List installed plugins, their grants and theme commands'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "enable" -d 'Let an installed plugin run again'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "disable" -d 'Stop an installed plugin from running; its files and themes stay'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "uninstall" -d 'Remove an installed plugin. Themes it added stay in the theme library'
complete -c pebrel -n "__fish_pebrel_using_subcommand plugin; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "check" -d 'Validate a ZIP theme and its resource hashes without installing it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "pack" -d 'Export a native theme JSON with its local background image as a ZIP'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "import" -d 'Install a verified ZIP into the local theme library without applying it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "limits" -d 'Print the authoritative package byte limits'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "catalog" -d 'Fetch the community theme catalog and show which entries are installed'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "install" -d 'Download a community theme, verify its pinned SHA-256, and add it to the library without applying it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and not __fish_seen_subcommand_from check pack import limits catalog install help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from check" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l output -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l author -r
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l preview -d 'Include a preview image for community browsing' -r -F
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l github -r
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l license -r
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -l version -r
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from pack" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from import" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from limits" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from catalog" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from install" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "check" -d 'Validate a ZIP theme and its resource hashes without installing it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "pack" -d 'Export a native theme JSON with its local background image as a ZIP'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "import" -d 'Install a verified ZIP into the local theme library without applying it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "limits" -d 'Print the authoritative package byte limits'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "catalog" -d 'Fetch the community theme catalog and show which entries are installed'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "install" -d 'Download a community theme, verify its pinned SHA-256, and add it to the library without applying it'
complete -c pebrel -n "__fish_pebrel_using_subcommand theme; and __fish_seen_subcommand_from help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand notify-test" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand prepare-wsl-hooks" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand setup-ai" -l ssh -d 'Install or remove hooks on an SSH host (alias or user@host)' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand setup-ai" -l wsl -d 'Install or remove hooks in a WSL distribution\'s own user configuration' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand setup-ai" -l wsl-user -d 'WSL user; defaults to that distribution\'s configured user' -r
complete -c pebrel -n "__fish_pebrel_using_subcommand setup-ai" -l remove -d 'Remove Pebrel-managed hooks for every supported agent and preserve other integrations. Without this flag, enable Claude Code and Codex plus agents explicitly enabled in settings'
complete -c pebrel -n "__fish_pebrel_using_subcommand setup-ai" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand ssh" -s h -l help -d 'Print help'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "session"
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "predict" -d 'Start a native AI agent with process-local Pebrel prompt predictions'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "view" -d 'Render Markdown, JSON tables, or Git progress in the current terminal'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "ctl" -d 'Agent-oriented terminal control: split panes, run commands, start Codex/Claude, send prompts, wait for state changes, and read verified terminal output'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "env" -d 'Report this pane\'s terminal identity, the control-plane path, and every command available to it. Answers even with no runtime reachable, so an agent can always discover what it has instead of guessing'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "window" -d 'Control terminal windows'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "tab" -d 'Control tabs within one terminal window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "pane" -d 'Inspect and drive terminal panes: list, read, send, paste, wait, and change layout'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "agent" -d 'Inspect and drive the AI agents running in panes: list, send, read, wait'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "migrate" -d 'Migrate the configuration file'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "config" -d 'Validate or create the Pebrel configuration'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "plugin" -d 'Check or invoke a local plugin package without starting a GUI or plugin daemon'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "theme" -d 'Export, verify, or import a portable ZIP theme package'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "notify-test" -d 'Test system notification (toast) delivery'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "prepare-wsl-hooks" -d 'Prepare the selected guest before the PowerShell integration enters WSL'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "setup-ai" -d 'Install (or --remove) AI hooks plus the Pebrel Runtime Skill for Codex and Claude Code'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "ssh" -d 'SSH with Pebrel shell integration bootstrapped on the remote host, so tab icons / spinner / cwd track the program running over the connection (claude, vim, cargo…). All arguments are forwarded to the system `ssh`'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and not __fish_seen_subcommand_from session predict view ctl env window tab pane agent migrate config plugin theme notify-test prepare-wsl-hooks setup-ai ssh help" -f -a "help" -d 'Print this message or the help of the given subcommand(s)'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from session" -f -a "list" -d 'List surviving local pane IDs, even while the GUI is offline'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from session" -f -a "watch" -d 'Follow a live pane as JSON lines, without taking over the keyboard'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "describe" -d 'Describe the protocol version, runtime version, and available capabilities'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "snapshot" -d 'Read the authoritative window, tab, pane, and task-state projection'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "screenshot" -d 'Capture a native Pebrel window as a PNG. The CLI creates a new file, never overwrites'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "orchestrate" -d 'Execute one typed multi-step terminal workflow in a single Runtime request'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "request" -d 'Send one JSON Runtime request from stdin or a file. Prefer stdin for secrets'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agents" -d 'List only panes Pebrel recognizes as AI agents, with semantic state and session identity'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-start" -d 'Start a verified AI CLI in a new terminal tab and assign a stable name'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-fork" -d 'Create an isolated Git worktree, then start a named AI CLI in that checkout'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-get" -d 'Resolve one managed agent by stable id or active name'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-prompt" -d 'Send one plain-text prompt to a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-paste" -d 'Paste one bounded UTF-8 block into a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-read" -d 'Read the terminal-buffer tail owned by a managed agent'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "agent-wait" -d 'Wait for the same managed-agent generation to reach a semantic state'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "subscribe" -d 'Stream state snapshots whenever their semantic content changes'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "new-window" -d 'Create and focus a new terminal window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "close-window" -d 'Close an idle window. Omitting --window targets the uniquely resolved window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "focus" -d 'Focus a window or one of its panes'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "new-tab" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "close-tab" -d 'Close an idle tab by its zero-based index'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "rename-tab" -d 'Set a tab\'s custom name. An empty value restores the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "color-tab" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "move-tab" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "split" -d 'Split the focused pane in the target window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "close-pane" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "notify-pane" -d 'Notify the user about a pane with the built-in bell flash/sound and a toast'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "zoom-pane" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "resize-pane" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "prompt" -d 'Send one plain-text prompt to a pane, optionally submitting it with Enter'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "paste" -d 'Paste one bounded UTF-8 block into a pane using bracketed-paste mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "read" -d 'Read the latest logical lines from a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "procs" -d 'List the real local process tree rooted at a pane\'s PTY shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "send-key" -d 'Send a restricted named control key using the pane\'s active terminal mode'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "run" -d 'Run one shell command and return its real OSC 133 exit status'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "exec-pane" -d 'Execute argv as an independent non-TTY child and capture stdout/stderr separately'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from ctl" -f -a "wait" -d 'Wait until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from window" -f -a "close" -d 'Close an idle window. Busy panes require confirmation in the GUI instead'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from tab" -f -a "new" -d 'Open a terminal tab, optionally running a program instead of the default shell'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from tab" -f -a "close" -d 'Close an idle tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from tab" -f -a "rename" -d 'Set a tab\'s custom name. Pass an empty name to restore the generated title'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from tab" -f -a "color" -d 'Set a tab\'s custom color (#rrggbb), or "none" to clear back to the theme default'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from tab" -f -a "move" -d 'Move a tab to another index in the same window'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "list" -d 'List every pane with its id, task state, cwd, and Git branch'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "read" -d 'Read the tail of a pane\'s real terminal buffer'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "send" -d 'Write one line into a pane, submitting it with Enter by default'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "paste" -d 'Paste bounded UTF-8 text as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "wait" -d 'Block until a pane reaches a semantic task state'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "exec" -d 'Execute an argv vector as an independent non-TTY child and capture both streams'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "close" -d 'Close an idle pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "zoom" -d 'Explicitly enable or disable focused-pane zoom for the pane\'s tab'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from pane" -f -a "resize" -d 'Set this pane\'s share of its direct parent split'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "list" -d 'List the panes running an AI CLI, with session identity and generation'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "send" -d 'Hand one task to an agent and submit it'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "delegate" -d 'Delegate one task and route the Agent\'s final answer back to this Agent pane'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "paste" -d 'Paste bounded UTF-8 text into an agent as one bracketed block'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "read" -d 'Read the tail of what an agent printed'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from agent" -f -a "wait" -d 'Block until an agent\'s turn ends'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from config" -f -a "check" -d 'Validate a Luau, TOML, or YAML configuration without opening the GUI'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from config" -f -a "init" -d 'Create an annotated Luau configuration template'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "check" -d 'Validate package metadata and entry paths without executing Luau'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "run" -d 'Invoke one declared native or Luau command; no resident plugin is started'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "install" -d 'Copy a package into the plugin library and record the grants given here'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "list" -d 'List installed plugins, their grants and theme commands'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "enable" -d 'Let an installed plugin run again'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "disable" -d 'Stop an installed plugin from running; its files and themes stay'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from plugin" -f -a "uninstall" -d 'Remove an installed plugin. Themes it added stay in the theme library'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "check" -d 'Validate a ZIP theme and its resource hashes without installing it'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "pack" -d 'Export a native theme JSON with its local background image as a ZIP'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "import" -d 'Install a verified ZIP into the local theme library without applying it'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "limits" -d 'Print the authoritative package byte limits'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "catalog" -d 'Fetch the community theme catalog and show which entries are installed'
complete -c pebrel -n "__fish_pebrel_using_subcommand help; and __fish_seen_subcommand_from theme" -f -a "install" -d 'Download a community theme, verify its pinned SHA-256, and add it to the library without applying it'
