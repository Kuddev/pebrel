package runner

import (
	"bytes"
	"context"
	"crypto/tls"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httptrace"
	"net/url"
	"regexp"
	"strconv"
	"strings"
	"sync/atomic"
	"time"
	"unicode"
)

type Result struct {
	Kind, Code, Detail string
	HTTP               int
	RetryAfter         time.Duration
	Latency            time.Duration
	Reused             bool
}

type Probe func(context.Context, Channel) Result

func NewProbe(c Config) (Probe, func()) {
	transport := http.DefaultTransport.(*http.Transport).Clone()
	transport.MaxIdleConns = c.MaxInflight * 2
	transport.MaxIdleConnsPerHost = c.MaxInflight
	transport.MaxConnsPerHost = c.MaxInflight
	transport.IdleConnTimeout = 90 * time.Second
	transport.DialContext = (&net.Dialer{Timeout: 10 * time.Second, KeepAlive: 30 * time.Second}).DialContext
	transport.TLSHandshakeTimeout = 10 * time.Second
	transport.ResponseHeaderTimeout = time.Duration(c.TimeoutSeconds * float64(time.Second))
	transport.ForceAttemptHTTP2 = true
	transport.TLSClientConfig = &tls.Config{MinVersion: tls.VersionTLS12}
	if c.ProxyURL != "" {
		proxy, _ := url.Parse(c.ProxyURL) // Config.Validate 已验证协议与地址。
		transport.Proxy = http.ProxyURL(proxy)
	}
	client := &http.Client{Transport: transport, CheckRedirect: func(*http.Request, []*http.Request) error {
		return http.ErrUseLastResponse // 凭据只发送到配置的地址，不跟随重定向。
	}}
	address := c.BaseURL
	if !strings.HasSuffix(address, "/responses") {
		address += "/responses"
	}
	payload, _ := json.Marshal(map[string]any{
		"model": c.Model, "stream": true, "store": false, "max_output_tokens": c.MaxOutputTokens,
		"reasoning":    map[string]string{"effort": "low"},
		"instructions": "Reply briefly. Do not use tools.",
		"input": []any{map[string]any{"role": "user", "content": []any{map[string]string{
			"type": "input_text", "text": "Reply with exactly OK.",
		}}}},
	})
	return func(ctx context.Context, ch Channel) Result {
		started := time.Now()
		var reused atomic.Bool
		ctx, cancel := context.WithTimeout(ctx, time.Duration(c.TimeoutSeconds*float64(time.Second)))
		defer cancel()
		ctx = httptrace.WithClientTrace(ctx, &httptrace.ClientTrace{GotConn: func(info httptrace.GotConnInfo) { reused.Store(info.Reused) }})
		req, err := http.NewRequestWithContext(ctx, http.MethodPost, address, bytes.NewReader(payload))
		if err != nil {
			return Result{Kind: "fatal", Code: "request_config", Detail: "请求配置有误"}
		}
		req.Header.Set("Authorization", "Bearer "+ch.Key)
		req.Header.Set("Content-Type", "application/json")
		req.Header.Set("Accept", "text/event-stream")
		resp, err := client.Do(req)
		if err != nil {
			kind := "retry"
			if ctx.Err() == context.Canceled {
				kind = "cancelled"
			}
			return Result{Kind: kind, Code: "network_error", Detail: "连接未完成，稍后重试", Latency: time.Since(started)}
		}
		defer resp.Body.Close()
		// 读至 EOF 才能复用 HTTP/1.1 连接；总超时和字节预算约束异常长流。
		body, readErr := io.ReadAll(io.LimitReader(resp.Body, 262145))
		result := ParseResponse(resp.StatusCode, resp.Header.Get("Content-Type"), body, c.AdmissionRule)
		if len(body) > 262144 || readErr != nil {
			result = Result{Kind: "retry", HTTP: resp.StatusCode, Code: "incomplete_stream", Detail: "响应中断或超出预算"}
		}
		if ctx.Err() == context.Canceled {
			result.Kind = "cancelled"
		}
		result.Detail = safeErrorDetail(result.Detail, ch.Key)
		result.Code = safeErrorDetail(result.Code, ch.Key)
		result.Latency, result.Reused = time.Since(started), reused.Load()
		result.RetryAfter = ParseRetryAfter(resp.Header.Get("Retry-After"), time.Now())
		return result
	}, transport.CloseIdleConnections
}

func ParseRetryAfter(value string, now time.Time) time.Duration {
	if seconds, err := strconv.ParseInt(value, 10, 32); err == nil && seconds > 0 {
		return time.Duration(seconds) * time.Second
	}
	if date, err := http.ParseTime(value); err == nil && date.After(now) {
		return date.Sub(now)
	}
	return 0
}

type response struct {
	Type     string                                `json:"type"`
	Status   string                                `json:"status"`
	Delta    string                                `json:"delta"`
	Error    *struct{ Code, Type, Message string } `json:"error"`
	Response *response                             `json:"response"`
	Output   []struct {
		Type    string                        `json:"type"`
		Content []struct{ Type, Text string } `json:"content"`
	} `json:"output"`
}

func (r response) hasText() bool {
	for _, item := range r.Output {
		for _, content := range item.Content {
			if item.Type == "message" && content.Type == "output_text" && strings.TrimSpace(content.Text) != "" {
				return true
			}
		}
	}
	return false
}

var codePattern = regexp.MustCompile(`^[a-zA-Z0-9_.-]{1,80}$`)
var credentialPattern = regexp.MustCompile(`(?i)sk-[a-z0-9_-]{8,}|Bearer[ \t]+[a-z0-9._~+/=-]+`)

func safeErrorDetail(detail, key string) string {
	// 上游可能在错误中回显凭据；先脱敏再截断，避免截断后的半截 Key 留在日志里。
	if key != "" {
		detail = strings.ReplaceAll(detail, key, "[REDACTED]")
	}
	detail = credentialPattern.ReplaceAllString(detail, "[REDACTED]")
	detail = strings.Map(func(r rune) rune {
		if unicode.IsControl(r) {
			return ' '
		}
		return r
	}, detail)
	runes := []rune(detail)
	if len(runes) > 320 {
		return string(runes[:320]) + "…"
	}
	return detail
}

func failure(status int, r response, accept400 bool) Result {
	result := Result{Kind: "fatal", HTTP: status, Detail: fmt.Sprintf("HTTP %d：请检查凭据、额度或请求参数", status)}
	if status == http.StatusBadRequest {
		result.Detail = "请求校验未通过，Key 可用性尚未确认"
		if r.Error != nil && strings.TrimSpace(r.Error.Message) != "" {
			result.Detail += "：" + r.Error.Message
		}
	}
	message := ""
	if r.Error != nil {
		message = strings.ToLower(r.Error.Code + " " + r.Error.Type + " " + r.Error.Message)
		if codePattern.MatchString(r.Error.Code) {
			result.Code = r.Error.Code
		}
	}
	if status == http.StatusUnauthorized || status == http.StatusForbidden {
		return result
	}
	for _, term := range []string{"insufficient_quota", "insufficient_balance", "invalid_api_key", "authentication_error", "permission_denied", "quota exceeded", "额度不足", "余额不足", "令牌无效", "令牌已过期"} {
		if strings.Contains(message, term) {
			return result
		}
	}
	if status == 500 && r.Error != nil && r.Error.Code == "get_channel_failed" && r.Error.Type == "new_api_error" {
		result.Kind, result.Detail = "busy", "当前可用渠道负载已达上限，继续排队"
	} else if status == 429 || strings.Contains(message, "rate_limit_exceeded") || strings.Contains(message, "rate_limit_error") {
		result.Kind, result.Detail = "limited", "上游限流，等待后重试"
	} else if status == http.StatusBadRequest && accept400 && r.Error != nil && strings.TrimSpace(message) != "" {
		// 400 是指定的业务入场信号，不是模型输出；鉴权、额度与限流始终优先处理。
		result.Kind, result.Detail = "policy_success", "命中 400 规则，保活中；本次未取得模型输出"
		if strings.TrimSpace(r.Error.Message) != "" {
			result.Detail += "：" + r.Error.Message
		}
	} else if status >= 500 || status == 408 || status == 409 {
		result.Kind, result.Detail = "retry", "上游暂时异常，退避重试"
	}
	return result
}

func ParseResponse(status int, contentType string, body []byte, admissionRule string) Result {
	invalid := Result{Kind: "retry", HTTP: status, Code: "incomplete_response", Detail: "尚未取得完整有效模型文本"}
	var r response
	if status != http.StatusOK || !strings.Contains(strings.ToLower(contentType), "text/event-stream") {
		err := json.Unmarshal(body, &r)
		if status != http.StatusOK {
			// 仅完整的 API 错误对象参与 400 规则，代理 HTML 或截断 JSON 不构成入场证据。
			return failure(status, r, err == nil && admissionRule == Rule400)
		}
		if err != nil {
			return invalid
		}
		if r.Error != nil {
			return failure(status, r, false)
		}
		if r.Status == "completed" && r.Error == nil && r.hasText() {
			return Result{Kind: "success", HTTP: status, Code: "model_response", Detail: "有效模型响应，保活中"}
		}
		return invalid
	}
	visible, completed := false, false
	for _, frame := range strings.Split(strings.ReplaceAll(string(body), "\r\n", "\n"), "\n\n") {
		var data []string
		for _, line := range strings.Split(frame, "\n") {
			if strings.HasPrefix(line, "data:") {
				data = append(data, strings.TrimPrefix(strings.TrimPrefix(line, "data:"), " "))
			}
		}
		payload := strings.Join(data, "\n")
		if payload == "" || payload == "[DONE]" {
			continue
		}
		r = response{}
		if json.Unmarshal([]byte(payload), &r) != nil {
			return invalid
		}
		switch r.Type {
		case "error", "response.failed":
			if r.Response != nil {
				r = *r.Response
			}
			return failure(500, r, false)
		case "response.incomplete":
			invalid.Code, invalid.Detail = "response_incomplete", "响应未完成，请检查输出预算"
			return invalid
		case "response.output_text.delta":
			visible = visible || strings.TrimSpace(r.Delta) != ""
		case "response.completed":
			if r.Response == nil || r.Response.Error != nil || r.Response.Status != "completed" {
				return invalid
			}
			completed, visible = true, visible || r.Response.hasText()
		}
	}
	if completed && visible {
		return Result{Kind: "success", HTTP: status, Code: "model_response", Detail: "有效模型响应，保活中"}
	}
	return invalid
}
