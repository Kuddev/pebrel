@echo off
cd /d "%~dp0.."
where pythonw >nul 2>&1
if errorlevel 1 (
    python "%~dp0codex_retry_gui.py" %*
    if errorlevel 1 pause
) else (
    start "" pythonw "%~dp0codex_retry_gui.py" %*
)
