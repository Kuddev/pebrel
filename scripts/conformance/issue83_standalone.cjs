// Keep the standalone Claude interactive. Retain booleans, never PTY output.
const fs = require('fs');
const pty = require(process.env.PEBREL_ISSUE83_NODE_PTY);
const [shell, shim, cwd, output] = process.argv.slice(2);
let tail = '';
let reply = false;
let ending = false;
const child = pty.spawn(shell, ['-NoLogo', '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', shim], {
  name: 'xterm-256color', cols: 100, rows: 30, cwd,
  env: {...process.env, TERM: 'xterm-256color'},
  useConpty: true,
});
function stop() {
  if (!ending) { ending = true; child.kill(); }
}
const timer = setTimeout(stop, 45000);
child.onData(data => {
  // Answer the small terminal capability probes used by the real TUI.
  if (data.includes('\x1b[6n')) child.write('\x1b[1;1R');
  if (data.includes('\x1b[c')) child.write('\x1b[?1;2c');
  if (data.includes('\x1b[>c')) child.write('\x1b[>0;0;0c');
  if (data.includes('\x1b[?u')) child.write('\x1b[?0u');
  tail = (tail + data).slice(-8192);
  if (tail.includes('PEBREL_CLAUDE_WAITING')) { reply = true; stop(); }
});
child.onExit(() => {
  clearTimeout(timer);
  const text = tail.toLowerCase();
  const result = {
    reply_seen: reply,
    trust_prompt: text.includes('do you trust'),
    api_key_confirmation: text.includes('do you want to use this api key'),
    onboarding_prompt: text.includes('choose the text style'),
    connection_error: text.includes('connection error'),
    auth_error: text.includes('invalid api key'),
  };
  fs.writeFileSync(output, JSON.stringify(result));
  console.log(JSON.stringify(result));
  process.exit(reply ? 0 : 1);
});
