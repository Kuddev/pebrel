package main

import (
	"context"
	"errors"
	"runtime"
	"time"

	"github.com/energye/systray"
	wails "github.com/wailsapp/wails/v2/pkg/runtime"
	"queuekeeper/internal/notify"
	"queuekeeper/internal/platform"
)

func (a *App) startup(ctx context.Context) {
	a.mu.Lock()
	if a.closed {
		a.mu.Unlock()
		return
	}
	a.window = ctx
	a.notifier = notify.New(a.ctx, ctx, a.engine.Log)
	autoStart := a.config.AutoStart
	// 注册后台作用域与退出串行化，避免窗口刚关闭时 Wait 已结束而 Add 才发生。
	a.wg.Add(3)
	a.mu.Unlock()
	wails.OnNotificationResponse(ctx, func(result wails.NotificationResult) {
		if result.Error == nil {
			a.Show()
		}
	})
	go a.watchEvents()
	go func() {
		defer a.wg.Done()
		platform.KeepAwake(a.ctx, func() bool {
			a.mu.Lock()
			keep := a.config.KeepAwake
			a.mu.Unlock()
			return keep && a.engine.Busy()
		}, a.engine.Log)
	}()
	go func() {
		defer a.wg.Done()
		ticker := time.NewTicker(3 * time.Second)
		defer ticker.Stop()
		for {
			select {
			case <-a.ctx.Done():
				return
			case <-ticker.C:
				a.RefreshLocal()
			}
		}
	}()
	go a.runTray()
	if autoStart {
		if err := a.Start(""); err != nil {
			a.engine.Log("start_error", err.Error())
		}
	}
}

func (a *App) runTray() {
	// 托盘窗口与消息泵固定在自己的 Windows 线程，不抢占 WebView2 的主消息泵。
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	defer close(a.trayDone)
	systray.Run(func() {
		if a.ctx.Err() != nil {
			systray.Quit()
			return
		}
		systray.SetIcon(trayIcon)
		systray.SetTooltip("QueueKeeper · Codex 排队与保活")
		systray.SetOnClick(func(systray.IMenu) { a.Show() })
		systray.SetOnDClick(func(systray.IMenu) { a.Show() })
		systray.AddMenuItem("打开看板", "").Click(a.Show)
		systray.AddMenuItem("停止全部", "").Click(func() { a.Stop("") })
		systray.AddSeparator()
		systray.AddMenuItem("退出 QueueKeeper", "").Click(a.Quit)
		a.trayReady.Store(true)
		if a.ctx.Err() != nil {
			systray.Quit()
		}
	}, func() { a.trayReady.Store(false) })
}

func (a *App) Show() {
	a.mu.Lock()
	ctx := a.window
	closed := a.closed
	a.mu.Unlock()
	if ctx != nil && !closed {
		wails.WindowShow(ctx)
		wails.WindowUnminimise(ctx)
	}
}

func (a *App) Background() error {
	if !a.trayReady.Load() {
		return errors.New("托盘仍未就绪，请保留主窗口")
	}
	a.mu.Lock()
	ctx := a.window
	a.mu.Unlock()
	if ctx != nil {
		wails.WindowHide(ctx)
	}
	return nil
}

func (a *App) beforeClose(ctx context.Context) bool {
	if !a.quitting.Load() && a.trayReady.Load() {
		wails.WindowHide(ctx)
		return true
	}
	return false
}

func (a *App) Quit() {
	a.quitting.Store(true)
	a.mu.Lock()
	ctx := a.window
	a.mu.Unlock()
	if ctx != nil {
		wails.Quit(ctx)
	}
}

func (a *App) shutdown(context.Context) {
	a.close()
	if a.trayReady.Load() {
		systray.Quit()
		select {
		case <-a.trayDone:
		case <-time.After(2 * time.Second):
		}
	}
}
