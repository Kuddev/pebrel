package main

import (
	"encoding/json"
	"fmt"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"queuekeeper/internal/runner"
	"queuekeeper/internal/storage"
)

func TestAppLocalKeysAdmissionSwitchAndSettings(t *testing.T) {
	var mu sync.Mutex
	counts := map[string]int{}
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		mu.Lock()
		counts[r.Header.Get("Authorization")]++
		n := counts[r.Header.Get("Authorization")]
		mu.Unlock()
		w.Header().Set("Content-Type", "application/json")
		if n < 3 {
			w.WriteHeader(500)
			fmt.Fprint(w, `{"error":{"code":"get_channel_failed","type":"new_api_error"}}`)
			return
		}
		if r.Header.Get("Authorization") == "Bearer TOKEN_B" {
			w.WriteHeader(400)
			fmt.Fprint(w, `{"error":{"code":"invalid_responses_request","message":"invalid codex request"}}`)
			return
		}
		fmt.Fprint(w, `{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"OK"}]}]}`)
	}))
	defer server.Close()
	dir, home := t.TempDir(), t.TempDir()
	c := runner.Defaults()
	c.BaseURL = server.URL + "/v1"
	c.CodexHome = home
	c.KeepaliveSeconds = .2
	c.Channels = []runner.Channel{{ID: "a", Name: "A", Key: "TOKEN_A"}, {ID: "b", Name: "B", Key: "TOKEN_B"}}
	// 复现更新前的设置：新增入场规则缺省时默认启用 400，既有 Key 保持不变。
	data, _ := json.Marshal(c)
	var legacy map[string]any
	_ = json.Unmarshal(data, &legacy)
	delete(legacy, "admissionRule")
	if err := storage.WriteJSON(filepath.Join(dir, "settings.dpapi"), legacy); err != nil {
		t.Fatal(err)
	}
	config := "model_provider='custom'\nmodel='gpt-6-astra'\n[model_providers.custom]\nbase_url='" + c.BaseURL + "'\nwire_api='responses'\nrequires_openai_auth=true\n"
	if err := os.WriteFile(filepath.Join(home, "config.toml"), []byte(config), 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(home, "auth.json"), []byte(`{"OPENAI_API_KEY":"TOKEN_A"}`), 0600); err != nil {
		t.Fatal(err)
	}
	a, err := newApp(dir, home)
	if err != nil {
		t.Fatal(err)
	}
	defer a.close()
	initial := a.GetDashboard()
	if initial.BaseURL != c.BaseURL || initial.Model != c.Model || initial.DataDir != dir || initial.AdmissionRule != runner.Rule400 {
		t.Fatal("dashboard must identify the actual request and settings context")
	}
	if initial.Local.CurrentID != "a" {
		t.Fatal("current key was not selected")
	}
	if _, err := a.SwitchCodex("b"); err == nil {
		t.Fatal("unconfirmed key switched")
	}
	if err := a.Start(""); err != nil {
		t.Fatal(err)
	}
	deadline := time.Now().Add(4 * time.Second)
	for time.Now().Before(deadline) {
		s := a.GetDashboard().Runner
		if s.Channels[0].KeepaliveRequests > 1 && s.Channels[1].KeepaliveRequests > 1 {
			break
		}
		time.Sleep(5 * time.Millisecond)
	}
	s := a.GetDashboard()
	if s.Runner.Channels[0].KeepaliveRequests < 2 || s.Runner.Channels[1].KeepaliveRequests < 2 {
		t.Fatal("queue did not become keepalive")
	}
	if s.Runner.Channels[0].SuccessKind != "model_response" || s.Runner.Channels[0].PolicySuccesses != 0 ||
		s.Runner.Channels[1].SuccessKind != "http_400_policy" || s.Runner.Channels[1].Successes != 0 || s.Runner.Channels[1].PolicySuccesses < 2 {
		t.Fatal("API 400 and actual model response evidence were conflated")
	}
	admissions := 0
	for _, event := range s.Runner.Events {
		if event.Kind == "admitted" {
			admissions++
			if event.Channel == "B" && !strings.Contains(event.Message, "400 规则成功") {
				t.Fatal("policy admission did not produce an accurate notification event")
			}
		}
	}
	if admissions != 2 {
		t.Fatal("missing or duplicate admission notifications")
	}
	current, err := a.SwitchCodex("b")
	if err != nil || current.CurrentID != "b" {
		t.Fatalf("switch: %v", err)
	}
	if s = a.GetDashboard(); s.Runner.Running != 2 {
		t.Fatal("switch stopped workers")
	}
	public := a.GetConfig()
	public.DesktopNotify = !public.DesktopNotify
	if _, err := a.SaveConfig(public); err != nil {
		t.Fatal("notification settings blocked while running:", err)
	}
	public.Model = "OTHER_MODEL"
	if _, err := a.SaveConfig(public); err == nil {
		t.Fatal("connection modified during active work")
	}
	public = a.GetConfig()
	public.AdmissionRule = runner.Model200
	if _, err := a.SaveConfig(public); err == nil {
		t.Fatal("admission policy modified during active work")
	}
	payload, _ := json.Marshal(a.GetConfig())
	if strings.Contains(string(payload), "TOKEN_A") || strings.Contains(string(payload), "TOKEN_B") {
		t.Fatal("bridge exposed secret")
	}
	if local, err := a.RestoreCodex(); err != nil || local.CurrentID != "a" {
		t.Fatal("undo switch", err)
	}
	a.Stop("")
	a.close()
	var saved runner.Config
	if err := storage.ReadJSON(filepath.Join(dir, "settings.dpapi"), &saved); err != nil || saved.Channels[1].Key != "TOKEN_B" || saved.AdmissionRule != runner.Rule400 {
		t.Fatal("redacted UI save erased key", err)
	}
	actual, _ := os.ReadFile(filepath.Join(home, "config.toml"))
	if string(actual) != config {
		t.Fatal("Codex connection configuration changed")
	}
}
