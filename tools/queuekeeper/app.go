package main

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"sync"
	"sync/atomic"
	"time"

	"queuekeeper/internal/codex"
	"queuekeeper/internal/notify"
	"queuekeeper/internal/runner"
	"queuekeeper/internal/storage"
)

type LocalStatus struct {
	Home       string `json:"home"`
	Provider   string `json:"provider"`
	Model      string `json:"model"`
	BaseURL    string `json:"baseUrl"`
	CurrentID  string `json:"currentId"`
	Masked     string `json:"masked"`
	Switchable bool   `json:"switchable"`
	Message    string `json:"message"`
}

type Dashboard struct {
	Runner        runner.Snapshot `json:"runner"`
	Local         LocalStatus     `json:"local"`
	TrayReady     bool            `json:"trayReady"`
	BaseURL       string          `json:"baseUrl"`
	Model         string          `json:"model"`
	AdmissionRule string          `json:"admissionRule"`
	DataDir       string          `json:"dataDir"`
}

type App struct {
	mu         sync.Mutex
	config     runner.Config
	dataDir    string
	engine     *runner.Engine
	local      codex.Current
	localError error
	journal    *storage.Journal
	notifier   *notify.Service
	ctx        context.Context
	cancel     context.CancelFunc
	window     context.Context
	wg         sync.WaitGroup
	closeOnce  sync.Once
	closed     bool
	quitting   atomic.Bool
	trayReady  atomic.Bool
	trayDone   chan struct{}
}

func newApp(dataDir, homeOverride string) (*App, error) {
	if dataDir == "" {
		root, err := os.UserConfigDir()
		if err != nil {
			return nil, err
		}
		dataDir = filepath.Join(root, "QueueKeeper")
	}
	abs, err := filepath.Abs(dataDir)
	if err != nil {
		return nil, err
	}
	c := runner.Defaults()
	err = storage.ReadJSON(filepath.Join(abs, "settings.dpapi"), &c)
	fresh := os.IsNotExist(err)
	if err != nil && !fresh {
		return nil, err
	}
	if homeOverride != "" {
		c.CodexHome = homeOverride
	}
	if c.CodexHome == "" {
		c.CodexHome = codex.DefaultHome()
	}
	local, localErr := codex.Inspect(c.CodexHome)
	if fresh && localErr == nil && local.Switchable && codex.SameBase(local.BaseURL, c.BaseURL) {
		c.Channels = append(c.Channels, runner.Channel{ID: newID(), Name: "本地 Codex", Key: local.Key})
	}
	if err := c.Validate(); err != nil {
		return nil, err
	}
	if fresh {
		if err := storage.WriteJSON(filepath.Join(abs, "settings.dpapi"), c); err != nil {
			return nil, err
		}
	}
	journal, err := storage.OpenJournal(abs)
	if err != nil {
		return nil, err
	}
	ctx, cancel := context.WithCancel(context.Background())
	probe, cleanup := runner.NewProbe(c)
	return &App{config: c, dataDir: abs, local: local, localError: localErr, engine: runner.New(c, probe, cleanup),
		journal: journal, ctx: ctx, cancel: cancel, trayDone: make(chan struct{})}, nil
}

func newID() string {
	b := make([]byte, 12)
	if _, err := rand.Read(b); err != nil {
		panic(err)
	}
	return hex.EncodeToString(b)
}

func (a *App) GetConfig() runner.Config {
	a.mu.Lock()
	defer a.mu.Unlock()
	return a.config.Public()
}

func (a *App) localStatus() LocalStatus {
	c := a.local
	s := LocalStatus{Home: c.Home, Provider: c.Provider, Model: c.Model, BaseURL: c.BaseURL, Switchable: c.Switchable, Message: c.Reason}
	if a.localError != nil {
		s.Message = a.localError.Error()
		s.Switchable = false
	}
	if c.Key != "" {
		s.Masked = runner.Mask(c.Key)
	}
	if !codex.SameBase(c.BaseURL, a.config.BaseURL) {
		s.Switchable = false
		if a.localError == nil {
			s.Message = "本地 Codex 与排队的 Base URL 不同；切换前请对齐地址"
		}
	} else {
		for _, ch := range a.config.Channels {
			if ch.Key == c.Key {
				s.CurrentID = ch.ID
				break
			}
		}
	}
	return s
}

func (a *App) GetDashboard() Dashboard {
	a.mu.Lock()
	defer a.mu.Unlock()
	return Dashboard{Runner: a.engine.Snapshot(), Local: a.localStatus(), TrayReady: a.trayReady.Load(),
		BaseURL: a.config.BaseURL, Model: a.config.Model, AdmissionRule: a.config.AdmissionRule, DataDir: a.dataDir}
}

func (a *App) save(c runner.Config) error {
	if a.closed {
		return errors.New("程序正在退出")
	}
	for i := range c.Channels {
		if c.Channels[i].ID == "" {
			c.Channels[i].ID = newID()
		}
		if c.Channels[i].Key == "" {
			for _, old := range a.config.Channels {
				if old.ID == c.Channels[i].ID {
					c.Channels[i].Key = old.Key
					break
				}
			}
		}
		c.Channels[i].Masked = ""
	}
	if c.Mail.Password == "" {
		c.Mail.Password = a.config.Mail.Password
	}
	c.Mail.HasPassword = false
	if err := c.Validate(); err != nil {
		return err
	}
	comparison := a.config
	comparison.Mail, comparison.DesktopNotify = c.Mail, c.DesktopNotify
	comparison.KeepAwake, comparison.AutoStart, comparison.CodexHome = c.KeepAwake, c.AutoStart, c.CodexHome
	reconfigure := !reflect.DeepEqual(c, comparison)
	if reconfigure && a.engine.Busy() {
		return errors.New("请先停止全部任务并等待请求结束，再修改连接、频率或渠道；通知设置可随时保存")
	}
	if err := storage.WriteJSON(filepath.Join(a.dataDir, "settings.dpapi"), c); err != nil {
		return errors.New("设置保存失败，请检查数据目录权限")
	}
	if reconfigure {
		probe, cleanup := runner.NewProbe(c)
		if err := a.engine.Configure(c, probe, cleanup); err != nil {
			cleanup()
			_ = storage.WriteJSON(filepath.Join(a.dataDir, "settings.dpapi"), a.config)
			return err
		}
	}
	a.config = c
	a.local, a.localError = codex.Inspect(c.CodexHome)
	a.engine.Log("settings", "设置已加密保存")
	return nil
}

func (a *App) SaveConfig(c runner.Config) (runner.Config, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if err := a.save(c); err != nil {
		return runner.Config{}, err
	}
	return a.config.Public(), nil
}

func (a *App) Start(id string) error {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.closed {
		return errors.New("程序正在退出")
	}
	return a.engine.Start(id)
}

func (a *App) Stop(id string) { a.engine.Stop(id) }

func (a *App) RefreshLocal() LocalStatus {
	a.mu.Lock()
	defer a.mu.Unlock()
	a.local, a.localError = codex.Inspect(a.config.CodexHome)
	return a.localStatus()
}

func (a *App) ImportLocal() (runner.Config, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	c, err := codex.Inspect(a.config.CodexHome)
	if err != nil {
		return runner.Config{}, err
	}
	if !c.Switchable || c.Key == "" {
		return runner.Config{}, errors.New(c.Reason)
	}
	if !codex.SameBase(c.BaseURL, a.config.BaseURL) {
		return runner.Config{}, errors.New("请先将排队 Base URL 与本地 Codex 对齐")
	}
	for _, ch := range a.config.Channels {
		if ch.Key == c.Key {
			return a.config.Public(), nil
		}
	}
	updated := a.config
	updated.Channels = append(append([]runner.Channel{}, a.config.Channels...), runner.Channel{ID: newID(), Name: "本地 Codex", Key: c.Key})
	if err := a.save(updated); err != nil {
		return runner.Config{}, err
	}
	return a.config.Public(), nil
}

func (a *App) SwitchCodex(id string) (LocalStatus, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.closed {
		return LocalStatus{}, errors.New("程序正在退出")
	}
	ready := false
	for _, v := range a.engine.Snapshot().Channels {
		if v.ID == id && v.State == "keeping_alive" && time.Since(v.LastSuccessAt) <= time.Duration((a.config.TimeoutSeconds+a.config.KeepaliveSeconds*2)*float64(time.Second)) {
			ready = true
		}
	}
	if !ready {
		return LocalStatus{}, errors.New("该 Key 尚未命中入场规则，或正在恢复连接；请等保活成功后切换")
	}
	for _, ch := range a.config.Channels {
		if ch.ID != id {
			continue
		}
		if err := codex.Switch(a.config.CodexHome, a.config.BaseURL, ch.Key, a.dataDir); err != nil {
			return LocalStatus{}, err
		}
		a.local, a.localError = codex.Inspect(a.config.CodexHome)
		a.engine.Log("codex_switch", "本地 Codex 配置已切换到 "+ch.Name+"；新会话生效")
		return a.localStatus(), nil
	}
	return LocalStatus{}, errors.New("渠道不存在")
}

func (a *App) RestoreCodex() (LocalStatus, error) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.closed {
		return LocalStatus{}, errors.New("程序正在退出")
	}
	if err := codex.Restore(a.config.CodexHome, a.dataDir); err != nil {
		return LocalStatus{}, err
	}
	a.local, a.localError = codex.Inspect(a.config.CodexHome)
	a.engine.Log("codex_switch", "已还原上一次切换前的 Codex 凭据")
	return a.localStatus(), nil
}

func (a *App) TestNotification(kind string) error {
	a.mu.Lock()
	n, c := a.notifier, a.config
	a.mu.Unlock()
	if n == nil {
		return errors.New("通知服务仍在初始化")
	}
	return n.Test(kind, c, runner.Event{At: time.Now(), Kind: "test", Channel: "测试通知", Message: "通知测试：已连接 QueueKeeper。"})
}

func (a *App) watchEvents() {
	defer a.wg.Done()
	journalFailed := false
	for event := range a.engine.Events {
		if !journalFailed {
			if a.journal.Write(event) != nil {
				journalFailed = true
				a.engine.Log("storage_error", "事件日志写入失败，本轮继续保留界面记录")
			}
		}
		if event.Kind == "admitted" || event.Kind == "requeued" || event.Kind == "failed" {
			a.mu.Lock()
			c := a.config
			a.mu.Unlock()
			a.notifier.Submit(event, c)
		}
	}
}

func (a *App) close() {
	a.closeOnce.Do(func() {
		a.mu.Lock()
		a.closed = true
		a.mu.Unlock()
		a.engine.Close()
		a.cancel()
		if a.notifier != nil {
			a.notifier.Close()
		}
		a.wg.Wait()
		_ = a.journal.Close()
	})
}
