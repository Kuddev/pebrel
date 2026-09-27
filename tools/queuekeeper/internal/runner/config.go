package runner

import (
	"errors"
	"fmt"
	"math"
	"net/mail"
	"net/url"
	"strings"
)

const (
	Rule400  = "rule_400"
	Model200 = "model_200"
)

type Channel struct {
	ID     string `json:"id"`
	Name   string `json:"name"`
	Key    string `json:"key"`
	Masked string `json:"masked,omitempty"`
}

type MailConfig struct {
	Enabled     bool   `json:"enabled"`
	Host        string `json:"host"`
	Port        int    `json:"port"`
	Security    string `json:"security"`
	Username    string `json:"username"`
	Password    string `json:"password"`
	HasPassword bool   `json:"hasPassword,omitempty"`
	From        string `json:"from"`
	To          string `json:"to"`
}

type Config struct {
	BaseURL          string     `json:"baseUrl"`
	Model            string     `json:"model"`
	AdmissionRule    string     `json:"admissionRule"`
	ProxyURL         string     `json:"proxyUrl"`
	KeyRPS           float64    `json:"keyRps"`
	TotalRPS         float64    `json:"totalRps"`
	Concurrency      int        `json:"concurrency"`
	MaxInflight      int        `json:"maxInflight"`
	KeepaliveSeconds float64    `json:"keepaliveSeconds"`
	TimeoutSeconds   float64    `json:"timeoutSeconds"`
	MaxOutputTokens  int        `json:"maxOutputTokens"`
	DurationHours    float64    `json:"durationHours"`
	DesktopNotify    bool       `json:"desktopNotify"`
	KeepAwake        bool       `json:"keepAwake"`
	AutoStart        bool       `json:"autoStart"`
	CodexHome        string     `json:"codexHome"`
	Channels         []Channel  `json:"channels"`
	Mail             MailConfig `json:"mail"`
}

func Defaults() Config {
	return Config{BaseURL: "https://anyrouter.top/v1", Model: "gpt-6-astra", AdmissionRule: Rule400, KeyRPS: 20, TotalRPS: 60,
		Concurrency: 2, MaxInflight: 12, KeepaliveSeconds: 2, TimeoutSeconds: 20, MaxOutputTokens: 256,
		DesktopNotify: true, KeepAwake: true, Channels: []Channel{}, Mail: MailConfig{Port: 465, Security: "tls"}}
}

func Mask(key string) string {
	if len(key) < 12 {
		return "••••••••"
	}
	return key[:6] + "••••••" + key[len(key)-4:]
}

func (c Config) Public() Config {
	c.Channels = append([]Channel{}, c.Channels...)
	for i := range c.Channels {
		c.Channels[i].Masked = Mask(c.Channels[i].Key)
		c.Channels[i].Key = ""
	}
	c.Mail.HasPassword = c.Mail.Password != ""
	c.Mail.Password = ""
	return c
}

func (c *Config) Validate() error {
	base := strings.TrimRight(strings.TrimSpace(c.BaseURL), "/")
	if !strings.Contains(base, "://") {
		base = "https://" + base
	}
	u, err := url.Parse(base)
	if err != nil || u.Hostname() == "" || u.User != nil || u.RawQuery != "" || u.Fragment != "" {
		return errors.New("Base URL 格式有误")
	}
	local := u.Hostname() == "localhost" || u.Hostname() == "127.0.0.1" || u.Hostname() == "::1"
	if u.Scheme != "https" && !(u.Scheme == "http" && local) {
		return errors.New("Base URL 应使用 HTTPS；本机联调支持 HTTP")
	}
	if u.Path == "" {
		base += "/v1"
	}
	c.BaseURL = base
	// 旧设置没有此字段；按已选择的业务规则升级，不改动凭据和其他调度参数。
	if c.AdmissionRule == "" {
		c.AdmissionRule = Rule400
	}
	if c.AdmissionRule != Rule400 && c.AdmissionRule != Model200 {
		return errors.New("入场判定应为 400 规则或 200 模型验证")
	}
	c.Model = strings.TrimSpace(c.Model)
	if strings.TrimSpace(c.Model) == "" || len(c.Model) > 120 {
		return errors.New("请填写模型名称")
	}
	if c.ProxyURL != "" {
		p, err := url.Parse(c.ProxyURL)
		if err != nil || p.Hostname() == "" || !strings.Contains("|http|https|socks5|socks5h|", "|"+p.Scheme+"|") {
			return errors.New("代理地址应为 HTTP、HTTPS 或 SOCKS5 URL")
		}
	}
	for _, v := range []struct {
		name            string
		value, min, max float64
	}{
		{"每 Key 频率", c.KeyRPS, 0.1, 50}, {"总频率", c.TotalRPS, 0.1, 500},
		{"保活间隔", c.KeepaliveSeconds, 0.2, 300}, {"请求超时", c.TimeoutSeconds, 1, 120},
		{"运行时长", c.DurationHours, 0, 8760},
	} {
		if math.IsNaN(v.value) || math.IsInf(v.value, 0) || v.value < v.min || v.value > v.max {
			return fmt.Errorf("%s应在 %g–%g 之间", v.name, v.min, v.max)
		}
	}
	if c.Concurrency < 1 || c.Concurrency > 8 || c.MaxInflight < 1 || c.MaxInflight > 128 {
		return errors.New("每 Key 并发应为 1–8，总并发应为 1–128")
	}
	if c.MaxOutputTokens < 16 || c.MaxOutputTokens > 4096 || len(c.Channels) > 32 {
		return errors.New("输出预算应为 16–4096，最多添加 32 个 Key")
	}
	ids, keys := map[string]bool{}, map[string]bool{}
	for i := range c.Channels {
		ch := &c.Channels[i]
		ch.Key, ch.Name = strings.TrimSpace(ch.Key), strings.TrimSpace(ch.Name)
		if ch.ID == "" || len(ch.ID) > 64 || ids[ch.ID] || ch.Name == "" || len([]rune(ch.Name)) > 60 || strings.ContainsAny(ch.Name, "\r\n\x00") {
			return errors.New("渠道名称或标识有误，请重新添加")
		}
		if ch.Key == "" || len(ch.Key) > 4096 || strings.ContainsAny(ch.Key, " \r\n\t\x00") || keys[ch.Key] {
			return errors.New("请填写完整且不重复的 API Key")
		}
		ids[ch.ID], keys[ch.Key] = true, true
	}
	return c.Mail.Validate()
}

func (m MailConfig) Validate() error {
	if !m.Enabled {
		return nil
	}
	if m.Host == "" || strings.ContainsAny(m.Host+m.Username, "\r\n\x00") || m.Port < 1 || m.Port > 65535 ||
		(m.Security != "tls" && m.Security != "starttls") || m.Username == "" || m.Password == "" {
		return errors.New("请填写完整的 SMTP 主机、端口、TLS 方式和登录凭据")
	}
	for _, address := range []string{m.From, m.To} {
		parsed, err := mail.ParseAddress(address)
		if err != nil || parsed.Address != address || strings.ContainsAny(address, "\r\n") {
			return errors.New("发件人和收件人应各填写一个完整邮箱地址")
		}
	}
	return nil
}
