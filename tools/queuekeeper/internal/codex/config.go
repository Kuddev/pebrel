package codex

import (
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"

	"github.com/pelletier/go-toml/v2"
	"queuekeeper/internal/storage"
)

type Current struct {
	Home       string `json:"home"`
	Provider   string `json:"provider"`
	BaseURL    string `json:"baseUrl"`
	Model      string `json:"model"`
	Switchable bool   `json:"switchable"`
	Reason     string `json:"reason"`
	Key        string `json:"-"`
	auth       []byte
	config     []byte
}

type provider struct {
	BaseURL      string `toml:"base_url"`
	WireAPI      string `toml:"wire_api"`
	RequiresAuth bool   `toml:"requires_openai_auth"`
	EnvKey       string `toml:"env_key"`
	Token        string `toml:"experimental_bearer_token"`
}

type profile struct {
	Provider string `toml:"model_provider"`
	Model    string `toml:"model"`
}

func DefaultHome() string {
	if home := os.Getenv("CODEX_HOME"); home != "" {
		return home
	}
	home, _ := os.UserHomeDir()
	return filepath.Join(home, ".codex")
}

func SameBase(a, b string) bool {
	return strings.EqualFold(strings.TrimRight(a, "/"), strings.TrimRight(b, "/"))
}

func Inspect(home string) (Current, error) {
	if home == "" {
		home = DefaultHome()
	}
	absolute, err := filepath.Abs(home)
	if err != nil {
		return Current{}, errors.New("Codex 配置目录格式有误")
	}
	c := Current{Home: absolute}
	c.config, err = os.ReadFile(filepath.Join(absolute, "config.toml"))
	if err != nil {
		return c, errors.New("未读取到 Codex config.toml，请检查配置目录")
	}
	var cfg struct {
		Provider  string              `toml:"model_provider"`
		Model     string              `toml:"model"`
		Profile   string              `toml:"profile"`
		Store     string              `toml:"cli_auth_credentials_store"`
		Forced    string              `toml:"forced_login_method"`
		Providers map[string]provider `toml:"model_providers"`
		Profiles  map[string]profile  `toml:"profiles"`
	}
	// 解析错误不向日志带出 TOML 原文，其中可能包含其他服务的密钥。
	if toml.Unmarshal(bytes.TrimPrefix(c.config, []byte{0xef, 0xbb, 0xbf}), &cfg) != nil {
		return c, errors.New("Codex config.toml 解析失败，文件保持原样")
	}
	if cfg.Profile != "" {
		p, ok := cfg.Profiles[cfg.Profile]
		if !ok {
			return c, errors.New("Codex 默认 profile 不存在")
		}
		if p.Provider != "" {
			cfg.Provider = p.Provider
		}
		if p.Model != "" {
			cfg.Model = p.Model
		}
	}
	c.Provider, c.Model = cfg.Provider, cfg.Model
	if c.Provider == "" {
		c.Provider = "openai"
	}
	p, found := cfg.Providers[c.Provider]
	if c.Provider == "openai" && !found {
		p = provider{BaseURL: "https://api.openai.com/v1", WireAPI: "responses", RequiresAuth: true}
	}
	c.BaseURL = p.BaseURL
	switch {
	case p.EnvKey != "":
		c.Key, c.Reason = os.Getenv(p.EnvKey), "当前 provider 从环境变量读取 Key，文件切换未启用"
	case p.Token != "":
		c.Key, c.Reason = p.Token, "当前 provider 使用内联凭据，文件切换未启用"
	case !p.RequiresAuth:
		c.Reason = "当前 provider 未启用 requires_openai_auth"
	case p.WireAPI != "responses":
		c.Reason = "当前 provider 未使用 Responses 协议"
	case cfg.Store != "" && cfg.Store != "file":
		c.Reason = "当前 Codex 使用系统凭据库，请使用文件凭据模式后重试"
	case cfg.Forced == "chatgpt":
		c.Reason = "当前 Codex 固定使用 ChatGPT 登录"
	}
	if c.Reason != "" {
		return c, nil
	}
	c.auth, err = os.ReadFile(filepath.Join(absolute, "auth.json"))
	if err != nil {
		return c, errors.New("未读取到 Codex auth.json，请先完成 API Key 登录")
	}
	var auth map[string]json.RawMessage
	if json.Unmarshal(bytes.TrimPrefix(c.auth, []byte{0xef, 0xbb, 0xbf}), &auth) != nil || auth == nil {
		return c, errors.New("Codex auth.json 解析失败，文件保持原样")
	}
	if token := auth["tokens"]; len(token) > 0 && string(token) != "null" {
		c.Reason = "检测到 ChatGPT 登录凭据；API Key 切换保持该登录不变"
		return c, nil
	}
	if mode := auth["auth_mode"]; len(mode) > 0 && string(mode) != "\"apikey\"" && string(mode) != "null" {
		c.Reason = "当前 auth_mode 不是 API Key 模式"
		return c, nil
	}
	if json.Unmarshal(auth["OPENAI_API_KEY"], &c.Key) != nil || c.Key == "" {
		c.Reason = "auth.json 未包含 API Key，请先在 Codex 中登录"
		return c, nil
	}
	c.Switchable = true
	c.Reason = "切换只更新 auth.json 的 OPENAI_API_KEY，模型与其他配置保持原样"
	return c, nil
}

type backup struct {
	Home   string
	Before []byte
	After  [32]byte
}

func backupPath(dir string) string { return filepath.Join(dir, "codex-auth.backup.dpapi") }

// 仅支持已核验的文件凭据场景，不把 keyring、环境变量或 OAuth 文件当作普通 Key 覆盖。
func Switch(home, baseURL, key, backupDir string) error {
	c, err := Inspect(home)
	if err != nil {
		return err
	}
	if !c.Switchable {
		return errors.New(c.Reason)
	}
	if !SameBase(c.BaseURL, baseURL) {
		return errors.New("本地 Codex 的 Base URL 与排队渠道不同，请先对齐地址")
	}
	if key == "" || strings.ContainsAny(key, " \r\n\t\x00") {
		return errors.New("目标 API Key 格式有误")
	}
	if c.Key == key {
		return nil
	}
	var auth map[string]json.RawMessage
	if err := json.Unmarshal(bytes.TrimPrefix(c.auth, []byte{0xef, 0xbb, 0xbf}), &auth); err != nil {
		return err
	}
	auth["OPENAI_API_KEY"], _ = json.Marshal(key)
	after, err := json.MarshalIndent(auth, "", "  ")
	if err != nil {
		return errors.New("新凭据编码失败")
	}
	after = append(after, '\n')
	path := filepath.Join(c.Home, "auth.json")
	current, err := os.ReadFile(path)
	if err != nil || !bytes.Equal(current, c.auth) {
		return errors.New("Codex 凭据发生变化，请刷新后重试")
	}
	config, err := os.ReadFile(filepath.Join(c.Home, "config.toml"))
	if err != nil || !bytes.Equal(config, c.config) {
		return errors.New("Codex 配置发生变化，请刷新后重试")
	}
	if err := storage.WriteJSON(backupPath(backupDir), backup{c.Home, c.auth, sha256.Sum256(after)}); err != nil {
		return errors.New("凭据备份未完成，原文件保持不变")
	}
	if err := storage.AtomicWrite(path, after); err != nil {
		return errors.New("凭据写入失败，已保留加密备份")
	}
	verified, err := Inspect(c.Home)
	if err != nil || verified.Key != key || !verified.Switchable {
		return errors.New("凭据写入后的核验未通过，请刷新本地配置状态")
	}
	return nil
}

func Restore(home, dir string) error {
	var b backup
	if err := storage.ReadJSON(backupPath(dir), &b); err != nil {
		return errors.New("未读取到上一次切换的加密备份")
	}
	if home == "" {
		home = DefaultHome()
	}
	abs, err := filepath.Abs(home)
	if err != nil || !strings.EqualFold(abs, b.Home) {
		return errors.New("备份属于另一个 Codex 目录")
	}
	path := filepath.Join(abs, "auth.json")
	current, err := os.ReadFile(path)
	if err != nil || sha256.Sum256(current) != b.After {
		return errors.New("凭据已被其他程序修改，保留当前文件，请重新选择目标 Key")
	}
	if err := storage.AtomicWrite(path, b.Before); err != nil {
		return errors.New("还原写入失败，备份仍保留")
	}
	verified, err := os.ReadFile(path)
	if err != nil || !bytes.Equal(verified, b.Before) {
		return errors.New("还原后的文件核验未通过")
	}
	return os.Remove(backupPath(dir))
}
