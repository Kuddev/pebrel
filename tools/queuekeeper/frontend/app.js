"use strict";

const $ = (id) => document.getElementById(id);
const stateLabels = Object.freeze({idle: "未启动", queuing: "排队中", keeping_alive: "保活中", recovering: "恢复连接", stopping: "停止中", stopped: "已停止", failed: "已失败"});
const runningStates = new Set(["queuing", "keeping_alive", "recovering", "stopping"]);
let config;
let dashboard;
let refreshing = false;
let lastEvent = -1;
const rows = new Map();
const count = new Intl.NumberFormat("zh-CN");
const clock = new Intl.DateTimeFormat("zh-CN", {hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false});

function api() {
  const bridge = window.go?.main?.App;
  if (!bridge) throw new Error("桌面服务尚未就绪，请通过 QueueKeeper.exe 打开程序。");
  return bridge;
}

function feedback(message, kind = "success") {
  $("feedback").textContent = message;
  $("feedback").dataset.kind = kind;
  $("feedback").hidden = false;
}

function lock(button, disabled) {
  button.disabled = button.dataset.busy === "1" || disabled;
}

async function action(button, work, message) {
  if (button.dataset.busy === "1") return;
  const original = button.textContent;
  button.dataset.busy = "1";
  button.disabled = true;
  button.setAttribute("aria-busy", "true");
  button.textContent = "处理中…";
  try {
    await work();
    if (message) feedback(message);
    return true;
  } catch (error) {
    feedback(String(error?.message || error), "error");
    return false;
  } finally {
    delete button.dataset.busy;
    button.removeAttribute("aria-busy");
    button.textContent = original;
    button.disabled = false;
    await refresh();
  }
}

function page(name) {
  document.querySelectorAll(".page").forEach((node) => { node.hidden = node.id !== `page-${name}`; });
  document.querySelectorAll("[data-page]").forEach((node) => {
    const selected = node.dataset.page === name;
    node.classList.toggle("selected", selected);
    if (selected) node.setAttribute("aria-current", "page"); else node.removeAttribute("aria-current");
  });
  window.scrollTo(0, 0);
}

function setText(node, text) {
  if (node.textContent !== text) node.textContent = text;
}

function elapsed(value) {
  if (!value || value.startsWith("0001")) return "—";
  const seconds = Math.max(0, Math.floor((Date.now() - new Date(value).getTime()) / 1000));
  return `${Math.floor(seconds / 3600).toString().padStart(2, "0")}:${Math.floor(seconds / 60 % 60).toString().padStart(2, "0")}:${(seconds % 60).toString().padStart(2, "0")}`;
}

function createRow(id) {
  const row = document.createElement("tr");
  // 静态骨架仅创建一次；刷新只更新文本，保留用户的焦点和操作按钮。
  row.innerHTML = `<td><div class="channel-name"></div><span class="key-mask"></span><span class="row-meta duration"></span></td>
    <td><span class="state"></span><span class="last-response"></span><span class="row-meta admission-evidence"></span></td>
    <td class="numeric"><strong class="request-count"></strong><span class="row-meta queue-count"></span><span class="row-meta keep-count"></span></td>
    <td class="numeric"><span class="rate"></span><span class="row-meta latency"></span><span class="row-meta reuse"></span></td>
    <td><button class="key-select" aria-pressed="false"></button><span class="row-meta next"></span></td>
    <td><div class="row-actions"><button class="toggle-task"></button><button class="row-edit edit-key">编辑</button><button class="row-edit delete-key">移除</button></div></td>`;
  row.querySelector(".toggle-task").addEventListener("click", (event) => {
    const current = dashboard.runner.channels.find((ch) => ch.id === id);
    const stop = runningStates.has(current.state);
    action(event.currentTarget, () => stop ? api().Stop(id) : api().Start(id), stop ? "已请求停止该 Key 的排队与保活。" : "任务已启动。");
  });
  row.querySelector(".key-select").addEventListener("click", (event) => {
    action(event.currentTarget, async () => { await api().SwitchCodex(id); }, "本地 Codex Key 已切换并核验。请新开或重启 Codex 会话使用新配置。");
  });
  row.querySelector(".edit-key").addEventListener("click", () => editChannel(id));
  row.querySelector(".delete-key").addEventListener("click", (event) => removeChannel(id, event.currentTarget));
  $("channels").append(row);
  rows.set(id, row);
  return row;
}

function renderChannel(ch, local, busy) {
  const row = rows.get(ch.id) || createRow(ch.id);
  const text = (selector, value) => setText(row.querySelector(selector), value);
  const selected = local.currentId === ch.id;
  row.classList.toggle("current", selected);
  text(".channel-name", ch.name);
  text(".key-mask", ch.masked);
  text(".duration", runningStates.has(ch.state) ? `本轮 ${elapsed(ch.startedAt)}` : "任务未运行");
  const status = row.querySelector(".state");
  status.className = `state ${ch.state}`;
  let label = stateLabels[ch.state] || ch.state;
  if (ch.state === "keeping_alive") label = ch.successKind === "http_400_policy" ? "400 规则保活" : "模型验证保活";
  if (ch.state === "failed" && ch.http === 400) label = ch.code === "invalid_responses_request" ? "请求不兼容" : "请求未通过";
  setText(status, label);
  const detail = ch.detail || "等待开始";
  const prefix = ch.http && !detail.startsWith(`HTTP ${ch.http}`) ? `HTTP ${ch.http} · ` : "";
  text(".last-response", prefix + detail);
  row.querySelector(".last-response").title = ch.code || "";
  text(".admission-evidence", ch.policySuccesses || ch.successes ? `400 规则 ${count.format(ch.policySuccesses)} 次 · 模型验证 ${count.format(ch.successes)} 次` : "");
  text(".request-count", count.format(ch.requests));
  text(".queue-count", `排队 ${count.format(ch.queueRequests)}`);
  text(".keep-count", `保活 ${count.format(ch.keepaliveRequests)}`);
  text(".rate", `${ch.rps.toFixed(1)} req/s`);
  text(".latency", ch.latencyMs ? `${Math.round(ch.latencyMs)} ms` : "— ms");
  text(".reuse", `连接复用 ${count.format(ch.reused)}`);
  const select = row.querySelector(".key-select");
  if (select.dataset.busy !== "1") setText(select, selected ? "● 当前配置" : ch.state === "keeping_alive" ? "切换使用" : "待就绪");
  select.setAttribute("aria-pressed", String(selected));
  select.setAttribute("aria-label", selected ? `${ch.name}，本地 Codex 当前配置` : `切换本地 Codex 到 ${ch.name}`);
  select.title = local.switchable ? (ch.successKind === "http_400_policy" ? "该 Key 按 400 规则保活；本次未取得模型输出" : "仅切换已入场且正在保活的 Key") : local.message;
  lock(select, selected || !local.switchable || ch.state !== "keeping_alive");
  text(".next", ch.state === "keeping_alive" ? `保活 ${ch.nextSeconds.toFixed(1)}s 后` : ch.state === "recovering" ? `重试 ${ch.nextSeconds.toFixed(1)}s 后` : "");
  const toggle = row.querySelector(".toggle-task");
  if (toggle.dataset.busy !== "1") setText(toggle, runningStates.has(ch.state) ? "停止" : "开始");
  lock(toggle, ch.state === "stopping" || (!runningStates.has(ch.state) && ch.pending > 0));
  for (const button of row.querySelectorAll(".row-edit")) {
    lock(button, busy);
    button.title = busy ? "停止全部任务后可编辑渠道" : "";
  }
}

function renderLocal(local) {
  const name = config.channels.find((ch) => ch.id === local.currentId)?.name;
  $("current-key").textContent = name || (local.masked ? "未加入渠道的 Key" : "未识别到文件凭据");
  $("current-key-meta").textContent = local.masked || "";
  $("current-home").textContent = local.home || "未设置 Codex 配置目录";
  $("local-provider").textContent = local.provider || "—";
  $("local-base").textContent = local.baseUrl || "—";
  $("local-model").textContent = local.model || "—";
  $("local-key").textContent = `${name ? `${name} · ` : ""}${local.masked || "—"}`;
  $("local-path").textContent = local.home ? `${local.home}\\auth.json` : "—";
  $("local-message").textContent = local.message;
}

function render(data) {
  dashboard = data;
  $("active-base").textContent = data.baseUrl;
  $("active-model").textContent = data.model;
  $("active-rule").textContent = data.admissionRule === "rule_400" ? "400 规则 / 有效模型响应" : "200 模型验证";
  $("data-dir").textContent = data.dataDir;
  const hostname = new URL(data.baseUrl).hostname;
  $("connection-kind").textContent = ["localhost", "127.0.0.1", "[::1]"].includes(hostname) ? "请求地址 · 本机联调" : "请求地址";
  const s = data.runner;
  const busy = s.running > 0 || s.inflight > 0;
  const activeIDs = new Set(s.channels.map((ch) => ch.id));
  for (const [id, row] of rows) if (!activeIDs.has(id)) { row.remove(); rows.delete(id); }
  for (const ch of s.channels) renderChannel(ch, data.local, busy);
  const ready = s.channels.filter((ch) => ch.state === "keeping_alive").length;
  $("metric-ready").textContent = String(ready);
  const policyReady = s.channels.filter((ch) => ch.state === "keeping_alive" && ch.successKind === "http_400_policy").length;
  $("metric-ready-kind").textContent = `400 规则 ${policyReady} · 模型验证 ${ready - policyReady}`;
  $("metric-queue").textContent = String(s.channels.filter((ch) => ["queuing", "recovering"].includes(ch.state)).length);
  $("metric-active").textContent = `${s.running} 个任务运行中`;
  $("metric-requests").textContent = count.format(s.channels.reduce((sum, ch) => sum + ch.requests, 0));
  $("metric-rps").textContent = s.channels.reduce((sum, ch) => sum + ch.rps, 0).toFixed(1);
  $("metric-inflight").textContent = `${s.inflight} / ${config.maxInflight} 个请求在途`;
  $("channel-count").textContent = `${s.channels.length} / 32`;
  $("empty-state").hidden = s.channels.length > 0;
  $("cooldown").hidden = s.cooldownSeconds <= 0;
  $("cooldown").textContent = `上游要求等待，${Math.ceil(s.cooldownSeconds)} 秒后恢复调度。`;
  lock($("stop-all"), !busy);
  lock($("start-all"), !s.channels.some((ch) => !runningStates.has(ch.state) && !ch.pending));
  lock($("add-channel"), busy || s.channels.length >= 32);
  $("add-channel").title = busy ? "停止全部任务后可添加渠道" : "";
  lock($("background"), !data.trayReady);
  lock($("import-local"), busy || !data.local.switchable);
  lock($("import-empty"), busy || !data.local.switchable);
  $("network-fields").disabled = busy;
  $("schedule-fields").disabled = busy;
  $("connection-lock").textContent = busy ? "任务运行中：连接和调度已锁定，持续运行选项仍可保存。" : "修改连接和渠道前，请先停止全部任务。";
  $("last-updated").textContent = `更新于 ${clock.format(new Date())}`;
  renderLocal(data.local);
  const eventID = s.events.at(-1)?.id || 0;
  if (eventID !== lastEvent) {
    lastEvent = eventID;
    const fragment = document.createDocumentFragment();
    for (const event of [...s.events].reverse().slice(0, 40)) {
      const li = document.createElement("li");
      if (event.kind.includes("error") || event.kind === "failed") li.className = "error";
      const time = document.createElement("time");
      time.textContent = clock.format(new Date(event.at)); time.dateTime = event.at;
      const channel = document.createElement("span"); channel.textContent = event.channel || "系统";
      const message = document.createElement("span"); message.textContent = event.message;
      li.append(time, channel, message); fragment.append(li);
    }
    if (!s.events.length) {
      const li = document.createElement("li"); li.textContent = "开始任务后，这里会记录状态变化。"; fragment.append(li);
    }
    $("events").replaceChildren(fragment);
  }
}

async function refresh() {
  if (refreshing || !config) return;
  refreshing = true;
  try { render(await api().GetDashboard()); }
  catch (error) { feedback(`状态更新失败：${String(error?.message || error)}`, "error"); }
  finally { refreshing = false; }
}

const connectionFields = {
  "base-url": "baseUrl", model: "model", "admission-rule": "admissionRule", "proxy-url": "proxyUrl", "timeout-seconds": "timeoutSeconds", "max-output-tokens": "maxOutputTokens",
  "key-rps": "keyRps", "total-rps": "totalRps", concurrency: "concurrency", "max-inflight": "maxInflight", "keepalive-seconds": "keepaliveSeconds", "duration-hours": "durationHours"
};

function loadForms() {
  for (const [id, key] of Object.entries(connectionFields)) $(id).value = config[key];
  $("keep-awake").checked = config.keepAwake;
  $("auto-start").checked = config.autoStart;
  $("desktop-notify").checked = config.desktopNotify;
  $("mail-enabled").checked = config.mail.enabled;
  for (const key of ["host", "port", "security", "username", "from", "to"]) $(`mail-${key}`).value = config.mail[key];
  $("codex-home").value = config.codexHome;
  passwordHint(); updateMailFields();
}

function passwordHint() {
  $("mail-password").value = "";
  $("mail-password").placeholder = config.mail.hasPassword ? "已保存，留空保持不变" : "SMTP 授权码";
  $("password-hint").textContent = config.mail.hasPassword ? "授权码已加密保存；输入新值才会替换。" : "使用邮箱服务商提供的 SMTP 授权码。";
}

function updateMailFields() {
  for (const input of $("mail-fields").querySelectorAll("input,select")) input.disabled = !$("mail-enabled").checked;
  lock($("test-mail"), !$("mail-enabled").checked);
}

async function save(next) {
  config = await api().SaveConfig(next);
  $("sidebar-model").textContent = config.model;
}

async function saveNotifications() {
  const next = structuredClone(config);
  next.desktopNotify = $("desktop-notify").checked;
  next.mail.enabled = $("mail-enabled").checked;
  for (const key of ["host", "security", "username", "password", "from", "to"]) next.mail[key] = $(`mail-${key}`).value;
  next.mail.port = Number($("mail-port").value);
  await save(next); passwordHint();
}

function editChannel(id) {
  const channel = config.channels.find((ch) => ch.id === id);
  $("channel-id").value = channel?.id || "";
  $("channel-name").value = channel?.name || "";
  $("channel-key").value = "";
  $("channel-key").required = !channel;
  $("channel-key").placeholder = channel ? "已保存，留空保持不变" : "API Key";
  $("channel-key-hint").textContent = channel ? `当前 ${channel.masked}；完整密钥不回传界面。` : "填写完整 Key。";
  $("channel-dialog-title").textContent = channel ? "编辑渠道" : "添加 Key";
  $("channel-error").hidden = true;
  $("channel-dialog").showModal();
  $("channel-name").focus();
}

async function removeChannel(id, button) {
  const name = config.channels.find((ch) => ch.id === id)?.name || "该渠道";
  $("confirm-message").textContent = `移除「${name}」？仅移除本程序内的渠道，不修改本地 Codex。`;
  $("confirm-dialog").returnValue = "cancel";
  $("confirm-dialog").showModal();
  const confirmed = await new Promise((resolve) => $("confirm-dialog").addEventListener("close", () => resolve($("confirm-dialog").returnValue === "confirm"), {once: true}));
  if (!confirmed) return;
  await action(button, async () => {
    const next = structuredClone(config); next.channels = next.channels.filter((ch) => ch.id !== id); await save(next);
  }, "渠道已移除。");
}

document.querySelectorAll("[data-page]").forEach((button) => button.addEventListener("click", () => page(button.dataset.page)));
document.querySelectorAll("[data-go]").forEach((button) => button.addEventListener("click", () => page(button.dataset.go)));
$("start-all").addEventListener("click", (e) => action(e.currentTarget, () => api().Start(""), "全部未运行的 Key 已开始排队。"));
$("stop-all").addEventListener("click", (e) => action(e.currentTarget, () => api().Stop(""), "已请求停止全部排队与保活，正在取消在途请求。"));
$("background").addEventListener("click", (e) => action(e.currentTarget, () => api().Background()));
$("quit").addEventListener("click", () => api().Quit());
$("add-channel").addEventListener("click", () => editChannel(""));
$("cancel-channel").addEventListener("click", () => $("channel-dialog").close());
$("channel-dialog").addEventListener("close", () => { $("channel-key").value = ""; });
$("mail-enabled").addEventListener("change", updateMailFields);

$("channel-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const id = $("channel-id").value;
  const channel = {id, name: $("channel-name").value, key: $("channel-key").value};
  const button = event.submitter;
  const next = structuredClone(config);
  const index = next.channels.findIndex((ch) => ch.id === id);
  if (index < 0) next.channels.push(channel); else next.channels[index] = channel;
  const ok = await action(button, () => save(next), "Key 已加密保存。");
  if (ok) $("channel-dialog").close();
  else { $("channel-error").textContent = $("feedback").textContent; $("channel-error").hidden = false; }
});

$("connection-form").addEventListener("submit", (event) => {
  event.preventDefault();
  action(event.submitter, async () => {
    const next = structuredClone(config);
    for (const [id, key] of Object.entries(connectionFields)) next[key] = $(id).type === "number" ? Number($(id).value) : $(id).value;
    next.keepAwake = $("keep-awake").checked; next.autoStart = $("auto-start").checked;
    await save(next); $("base-url").value = config.baseUrl;
  }, "连接与调度设置已保存。");
});
$("notifications-form").addEventListener("submit", (event) => { event.preventDefault(); action(event.submitter, saveNotifications, "通知设置已保存。"); });
$("test-desktop").addEventListener("click", (event) => action(event.currentTarget, async () => { await saveNotifications(); await api().TestNotification("desktop"); }, "Windows 通知接口已接受，请查看系统通知。"));
$("test-mail").addEventListener("click", (event) => action(event.currentTarget, async () => { await saveNotifications(); await api().TestNotification("mail"); }, "SMTP 服务器已接受测试邮件，请检查收件箱。"));
$("codex-form").addEventListener("submit", (event) => {
  event.preventDefault(); action(event.submitter, async () => { const next = structuredClone(config); next.codexHome = $("codex-home").value; await save(next); }, "配置目录已保存并重新读取。");
});
$("refresh-local").addEventListener("click", (e) => action(e.currentTarget, () => api().RefreshLocal(), "已重新读取本地 Codex 配置。"));
$("restore-local").addEventListener("click", (e) => action(e.currentTarget, () => api().RestoreCodex(), "已还原上一次切换前的凭据，请重新载入 Codex 配置。"));
for (const id of ["import-local", "import-empty"]) {
  $(id).addEventListener("click", (e) => action(e.currentTarget, async () => { config = await api().ImportLocal(); }, "本地 Key 已加入渠道，完整凭据不回传界面。"));
}

async function boot() {
  try {
    config = await api().GetConfig();
    $("sidebar-model").textContent = config.model;
    loadForms(); await refresh();
    setInterval(refresh, 1000);
  } catch (error) { feedback(String(error?.message || error), "error"); }
}
boot();
