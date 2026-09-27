package codex

import (
	"bytes"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"queuekeeper/internal/storage"
)

func fixture(t *testing.T) (string, string, []byte) {
	t.Helper()
	home, backups := t.TempDir(), t.TempDir()
	config := []byte("# preserve me\nmodel_provider = 'custom'\nmodel = 'gpt-6-astra'\n[model_providers.custom]\nbase_url = 'https://HOST/v1'\nwire_api = 'responses'\nrequires_openai_auth = true\n")
	if err := os.WriteFile(filepath.Join(home, "config.toml"), config, 0600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(home, "auth.json"), []byte(`{"OPENAI_API_KEY":"TOKEN_A","extra":{"keep":42}}`), 0600); err != nil {
		t.Fatal(err)
	}
	return home, backups, config
}

func TestSwitchPreservesConfigAndOtherAuthFieldsAndRestores(t *testing.T) {
	home, dir, config := fixture(t)
	if err := Switch(home, "https://HOST/v1", "TOKEN_B", dir); err != nil {
		t.Fatal(err)
	}
	c, err := Inspect(home)
	if err != nil || c.Key != "TOKEN_B" || !c.Switchable {
		t.Fatalf("inspect: %v", err)
	}
	public, _ := json.Marshal(c)
	if bytes.Contains(public, []byte("TOKEN_B")) {
		t.Fatal("key leaked via JSON")
	}
	actual, _ := os.ReadFile(filepath.Join(home, "config.toml"))
	if !bytes.Equal(config, actual) {
		t.Fatal("config modified")
	}
	auth, _ := os.ReadFile(filepath.Join(home, "auth.json"))
	if !bytes.Contains(auth, []byte(`"keep": 42`)) {
		t.Fatal("unrelated auth fields removed")
	}
	b, _ := os.ReadFile(backupPath(dir))
	if bytes.Contains(b, []byte("TOKEN_A")) {
		t.Fatal("backup is plaintext")
	}
	if err := Restore(home, dir); err != nil {
		t.Fatal(err)
	}
	c, _ = Inspect(home)
	if c.Key != "TOKEN_A" {
		t.Fatal("restore mismatch")
	}
}

func TestSwitchProtectsOtherLoginModesAndProviders(t *testing.T) {
	for _, mode := range []string{"oauth", "keyring", "env", "inline", "base"} {
		t.Run(mode, func(t *testing.T) {
			home, dir, config := fixture(t)
			path := filepath.Join(home, "auth.json")
			switch mode {
			case "oauth":
				_ = os.WriteFile(path, []byte(`{"OPENAI_API_KEY":"TOKEN_A","tokens":{"access_token":"OAUTH"}}`), 0600)
			case "keyring":
				config = append([]byte("cli_auth_credentials_store = 'keyring'\n"), config...)
			case "env":
				config = append(config, []byte("env_key = 'TOKEN_ENV'\n")...)
			case "inline":
				config = append(config, []byte("experimental_bearer_token = 'TOKEN_INLINE'\n")...)
			}
			_ = os.WriteFile(filepath.Join(home, "config.toml"), config, 0600)
			base := "https://HOST/v1"
			if mode == "base" {
				base = "https://OTHER/v1"
			}
			before, _ := os.ReadFile(path)
			if err := Switch(home, base, "TOKEN_B", dir); err == nil {
				t.Fatal("unexpected switch")
			}
			after, _ := os.ReadFile(path)
			if !bytes.Equal(before, after) {
				t.Fatal("protected file changed")
			}
		})
	}
}

func TestRestoreDoesNotOverwriteExternalEdit(t *testing.T) {
	home, dir, _ := fixture(t)
	if err := Switch(home, "https://HOST/v1", "TOKEN_B", dir); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(home, "auth.json")
	_ = os.WriteFile(path, []byte(`{"OPENAI_API_KEY":"TOKEN_C"}`), 0600)
	if err := Restore(home, dir); err == nil {
		t.Fatal("external edit overwritten")
	}
	data, _ := os.ReadFile(path)
	if !strings.Contains(string(data), "TOKEN_C") {
		t.Fatal("external edit lost")
	}
}

func TestEncryptedSettingsRoundtripAndAtomicReplacement(t *testing.T) {
	path := filepath.Join(t.TempDir(), "settings.dpapi")
	want := map[string]string{"key": "TOKEN_SECRET", "name": "中文渠道"}
	for i := 0; i < 2; i++ {
		if err := storage.WriteJSON(path, want); err != nil {
			t.Fatal(err)
		}
	}
	var got map[string]string
	if err := storage.ReadJSON(path, &got); err != nil {
		t.Fatal(err)
	}
	if got["key"] != want["key"] || got["name"] != want["name"] {
		t.Fatal("DPAPI roundtrip")
	}
	b, _ := os.ReadFile(path)
	if bytes.Contains(b, []byte(want["key"])) {
		t.Fatal("plaintext settings")
	}
	b[len(b)-1] ^= 0xff
	_ = os.WriteFile(path, b, 0600)
	if storage.ReadJSON(path, &got) == nil {
		t.Fatal("tampered settings accepted")
	}
}
