#!/usr/bin/env python3
"""Tkinter monitor for the serial Codex review runner; no third-party packages."""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import queue
import subprocess
import sys
import threading
import time
import tkinter as tk
from tkinter import filedialog, messagebox, scrolledtext, ttk


STATES = {
    "running": "正在审查", "retry_wait": "High demand，等待重试",
    "completed": "审查完成，已停止重试", "failed": "请求失败，已停止（请查看日志）",
    "incomplete": "收到不完整事件，已停止", "attempt_limit": "已达到最大尝试次数",
    "cancelled": "已停止", "stopped": "运行异常，已停止",
}


class RetryWindow:
    def __init__(self, root: tk.Tk, repo: Path):
        self.root = root
        self.process = None
        self.messages = queue.Queue(maxsize=2000)
        self.run_dir = None
        self.status_stamp = None
        self.last_state = None
        self.wait_until = 0.0
        self.started_at = 0.0
        self.closing = False
        self.stopping = False
        self.repo = tk.StringVar(value=str(repo))
        self.channels = tk.StringVar(value="")
        self.delays = tk.StringVar(value="1,2,3,4,5")
        self.limit = tk.StringVar(value="0")
        self.state = tk.StringVar(value="就绪：只读审查，遇到 High demand 自动重试")
        self.detail = tk.StringVar(value="尚未开始 · 0 表示不限重试次数 · 渠道文件留空则使用 Codex 默认配置")
        self.elapsed = tk.StringVar(value="")
        root.title("Codex 重试审查器")
        root.geometry("960x760")
        root.minsize(760, 560)
        root.configure(background="#f3f5f9")
        style = ttk.Style(root)
        if "clam" in style.theme_names():
            style.theme_use("clam")
        style.configure("TFrame", background="#f3f5f9")
        style.configure("TLabel", background="#f3f5f9", font=("Microsoft YaHei UI", 10))
        style.configure("Title.TLabel", font=("Microsoft YaHei UI", 19, "bold"))
        style.configure("Status.TLabel", foreground="#174ea6", font=("Microsoft YaHei UI", 12, "bold"))
        style.configure("TButton", padding=(12, 9), font=("Microsoft YaHei UI", 10))
        style.configure("TEntry", padding=7)
        frame = ttk.Frame(root, padding=22)
        frame.pack(fill="both", expand=True)
        frame.columnconfigure(1, weight=1)
        frame.rowconfigure(9, weight=1)
        ttk.Label(frame, text="Codex 重试审查器", style="Title.TLabel").grid(
            row=0, column=0, columnspan=3, sticky="w", pady=(0, 7))
        ttk.Label(frame, text="Windows 主机 · 串行请求 · 多渠道各自退避 · 完整报告生成后自动停止").grid(
            row=1, column=0, columnspan=3, sticky="w", pady=(0, 20))
        ttk.Label(frame, text="审查目录").grid(row=2, column=0, sticky="w", padx=(0, 14))
        self.repo_entry = ttk.Entry(frame, textvariable=self.repo)
        self.repo_entry.grid(row=2, column=1, sticky="ew")
        self.browse_button = ttk.Button(frame, text="浏览…", command=self.browse)
        self.browse_button.grid(row=2, column=2, padx=(10, 0))
        ttk.Label(frame, text="渠道文件（可选）").grid(row=3, column=0, sticky="w", padx=(0, 14), pady=(10, 0))
        self.channels_entry = ttk.Entry(frame, textvariable=self.channels)
        self.channels_entry.grid(row=3, column=1, sticky="ew", pady=(10, 0))
        self.channels_button = ttk.Button(frame, text="浏览…", command=self.browse_channels)
        self.channels_button.grid(row=3, column=2, padx=(10, 0), pady=(10, 0))
        options = ttk.Frame(frame)
        options.grid(row=4, column=0, columnspan=3, sticky="ew", pady=14)
        ttk.Label(options, text="循环间隔（秒）").pack(side="left")
        self.delay_entry = ttk.Entry(options, textvariable=self.delays, width=18)
        self.delay_entry.pack(side="left", padx=(10, 24))
        ttk.Label(options, text="最大尝试次数").pack(side="left")
        self.limit_entry = ttk.Entry(options, textvariable=self.limit, width=8)
        self.limit_entry.pack(side="left", padx=10)
        ttk.Label(options, text="0 = 不限").pack(side="left")
        buttons = ttk.Frame(frame)
        buttons.grid(row=5, column=0, columnspan=3, sticky="w", pady=(0, 18))
        self.start_button = ttk.Button(buttons, text="▶  开始审查", command=self.start)
        self.start_button.pack(side="left", padx=(0, 10))
        self.stop_button = ttk.Button(buttons, text="■  停止", command=self.stop, state="disabled")
        self.stop_button.pack(side="left", padx=(0, 10))
        self.report_button = ttk.Button(buttons, text="打开报告", command=self.open_report, state="disabled")
        self.report_button.pack(side="left", padx=(0, 10))
        self.logs_button = ttk.Button(buttons, text="日志目录", command=self.open_logs, state="disabled")
        self.logs_button.pack(side="left")
        ttk.Label(frame, textvariable=self.state, style="Status.TLabel", wraplength=850).grid(
            row=6, column=0, columnspan=3, sticky="w")
        ttk.Label(frame, textvariable=self.detail, wraplength=850).grid(
            row=7, column=0, columnspan=3, sticky="w", pady=(6, 2))
        ttk.Label(frame, textvariable=self.elapsed).grid(
            row=8, column=0, columnspan=3, sticky="w", pady=(0, 12))
        self.log = scrolledtext.ScrolledText(
            frame, background="#111827", foreground="#dbeafe", insertbackground="white",
            font=("Consolas", 10), wrap="word", padx=12, pady=12, state="disabled",
        )
        self.log.grid(row=9, column=0, columnspan=3, sticky="nsew")
        self.append("点击“开始审查”运行主机 Codex。过程与最终回答将在这里显示。\n")
        root.protocol("WM_DELETE_WINDOW", self.close)
        root.after(200, self.tick)

    def append(self, text):
        self.log.configure(state="normal")
        self.log.insert("end", text)
        # Keep the widget bounded; complete event logs remain on disk.
        lines = int(self.log.index("end-1c").split(".")[0])
        if lines > 4000:
            self.log.delete("1.0", f"{lines - 3500}.0")
        self.log.see("end")
        self.log.configure(state="disabled")

    def browse(self):
        directory = filedialog.askdirectory(initialdir=self.repo.get())
        if directory:
            self.repo.set(directory)

    def browse_channels(self):
        chosen = filedialog.askopenfilename(
            initialdir=self.repo.get(), filetypes=[("TOML", "*.toml"), ("所有文件", "*.*")])
        if chosen:
            self.channels.set(chosen)

    def set_busy(self, busy):
        for widget in (self.start_button, self.repo_entry, self.browse_button,
                       self.channels_entry, self.channels_button, self.delay_entry, self.limit_entry):
            widget.configure(state="disabled" if busy else "normal")
        self.stop_button.configure(state="normal" if busy else "disabled")

    def start(self):
        if self.process is not None:
            return
        # Share validation with the runner, without performing network requests.
        from codex_retry import intervals
        try:
            intervals(self.delays.get())
            limit = int(self.limit.get())
            repo = Path(self.repo.get()).resolve()
            if limit < 0 or not repo.is_dir() or not (repo / ".git").exists():
                raise ValueError("请选择 Git 仓库目录；最大尝试次数必须为非负整数。")
            channels = self.channels.get().strip()
            if channels and not Path(channels).is_file():
                raise ValueError("渠道文件不存在；留空则使用 Codex 默认配置。")
        except (ValueError, argparse.ArgumentTypeError) as exc:
            messagebox.showerror("无法开始", str(exc), parent=self.root)
            return
        command = [sys.executable, "-u", str(Path(__file__).with_name("codex_retry.py")),
                   "--repo", str(repo), "--intervals", self.delays.get(), "--max-attempts", str(limit), "--apply"]
        if channels:
            command += ["--channels", channels]
        options = {"creationflags": subprocess.CREATE_NEW_PROCESS_GROUP} if os.name == "nt" else {
            "start_new_session": True,
        }
        try:
            self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                            encoding="utf-8", errors="replace",
                                            env={**os.environ, "PYTHONIOENCODING": "utf-8"}, **options)
        except OSError as exc:
            messagebox.showerror("启动失败", str(exc), parent=self.root)
            return
        self.run_dir = None
        self.status_stamp = None
        self.last_state = None
        self.wait_until = 0.0
        self.started_at = time.monotonic()
        self.stopping = False
        self.state.set("正在启动主机 Codex…")
        self.detail.set("等待本轮日志")
        self.report_button.configure(state="disabled")
        self.logs_button.configure(state="disabled")
        self.set_busy(True)
        self.append("\n—— 开始新的审查 ——\n")
        threading.Thread(target=self.read_output, args=(self.process,), daemon=True).start()

    def read_output(self, process):
        with process.stdout:
            for line in process.stdout:
                self.messages.put(line)
        process.wait()
        self.messages.put(None)

    def stop(self):
        if self.process and self.process.poll() is None and not self.stopping:
            self.stopping = True
            self.state.set("正在停止并清理本轮进程…")
            self.stop_button.configure(state="disabled")
            self.request_stop()

    def request_stop(self):
        if self.run_dir:
            try:
                (self.run_dir / "stop.request").touch()
            except OSError as exc:
                self.append(f"停止请求失败：{exc}\n")
                self.stopping = False
                self.stop_button.configure(state="normal")

    def close(self):
        self.closing = True
        if self.process:
            self.stop()
        else:
            self.root.destroy()

    def open_path(self, path):
        try:
            if os.name == "nt":
                os.startfile(str(path))
            else:
                subprocess.Popen(["xdg-open", str(path)])
        except OSError as exc:
            messagebox.showerror("无法打开", str(exc), parent=self.root)

    def announce_completion(self):
        # The report is the one outcome with a pending action, so it gets the
        # bell, the foreground and a modal; every other end state stays in the log.
        self.root.bell()
        self.root.deiconify()
        self.root.lift()
        self.root.focus_force()
        if messagebox.askyesno("审查完成", "Codex 已生成完整审查报告，现在打开吗？", parent=self.root):
            self.open_report()

    def open_report(self):
        if self.run_dir and (self.run_dir / "review.md").is_file():
            self.open_path(self.run_dir / "review.md")

    def open_logs(self):
        if self.run_dir:
            self.open_path(self.run_dir)

    def refresh_status(self):
        if not self.run_dir:
            return
        try:
            data = json.loads((self.run_dir / "status.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return
        stamp = data.get("updated_at")
        if stamp != self.status_stamp:
            self.status_stamp = stamp
            if not self.stopping:
                self.state.set(STATES.get(data["state"], data["state"]))
            channel = data.get("channel")
            self.detail.set(f"第 {data['attempt']} 次尝试" + (f" · 渠道 {channel}" if channel else "")
                            + f" · 日志：{self.run_dir.name}")
            delay = data.get("next_delay_seconds", 0)
            self.wait_until = time.monotonic() + delay if delay else 0
            self.report_button.configure(state="normal" if data["state"] == "completed" else "disabled")
            self.last_state = data["state"]

    def tick(self):
        for _ in range(100):
            try:
                line = self.messages.get_nowait()
            except queue.Empty:
                break
            if line is None:
                self.refresh_status()
                if not self.run_dir:
                    self.state.set("启动失败，请查看日志")
                elif self.process and self.process.returncode and not self.stopping:
                    self.state.set("运行已停止，请查看本轮日志")
                self.process = None
                self.stopping = False
                self.set_busy(False)
                if self.closing:
                    self.root.destroy()
                    return
                if self.last_state == "completed":
                    self.announce_completion()
            else:
                self.append(line)
                if "] Logs: " in line:
                    self.run_dir = Path(line.split("] Logs: ", 1)[1].strip())
                    self.logs_button.configure(state="normal")
                    if self.stopping:
                        self.request_stop()
        self.refresh_status()
        if self.process:
            seconds = int(time.monotonic() - self.started_at)
            text = f"已运行 {seconds // 60:02d}:{seconds % 60:02d}"
            if self.wait_until and not self.stopping:
                text += f" · 下次重试约 {max(0, self.wait_until - time.monotonic()):.1f} 秒"
            self.elapsed.set(text)
        self.root.after(100, self.tick)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--start", action="store_true", help="start review when the window opens")
    args = parser.parse_args()
    root = tk.Tk()
    app = RetryWindow(root, args.repo)
    if args.start:
        root.after(300, app.start)
    root.mainloop()


if __name__ == "__main__":
    main()
