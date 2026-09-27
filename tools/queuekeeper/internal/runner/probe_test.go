package runner

import (
	"context"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

const completed = `{"status":"completed","output":[{"type":"message","content":[{"type":"output_text","text":"OK"}]}]}`
const busyResponse = `{"error":{"code":"get_channel_failed","type":"new_api_error","message":"当前可用渠道负载已达上限，请稍后重试"}}`
const codex400 = `{"error":{"code":"invalid_responses_request","message":"invalid codex request"}}`

func TestAdmissionRequiresCompletedModelText(t *testing.T) {
	for _, tc := range []struct {
		name                    string
		status                  int
		contentType, body, kind string
	}{
		{"JSON completion", 200, "application/json", completed, "success"},
		{"malformed JSON", 200, "application/json", completed + "broken", "retry"},
		{"empty 200", 200, "application/json", `{}`, "retry"},
		{"arbitrary 400", 400, "application/json", completed, "fatal"},
		{"capacity", 500, "application/json", busyResponse, "busy"},
		{"rate limit", 429, "application/json", `{}`, "limited"},
		{"quota", 429, "application/json", `{"error":{"code":"insufficient_quota"}}`, "fatal"},
		{"authentication", 401, "application/json", `{}`, "fatal"},
		{"SSE completion", 200, "text/event-stream", "data: {\"type\":\"response.completed\",\"response\":" + completed + "}\r\n\r\n", "success"},
		{"delta alone", 200, "text/event-stream", "data: {\"type\":\"response.output_text.delta\",\"delta\":\"OK\"}\n\n", "retry"},
		{"missing final status", 200, "text/event-stream", "data: {\"type\":\"response.completed\",\"response\":{}}\n\n", "retry"},
		{"truncated stream", 200, "text/event-stream", "data: {\"type\":\"response.completed\"", "retry"},
		{"SSE auth error", 200, "text/event-stream", "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"code\":\"invalid_api_key\"}}}\n\n", "fatal"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := ParseResponse(tc.status, tc.contentType, []byte(tc.body), Model200); got.Kind != tc.kind {
				t.Fatalf("got %+v, want %s", got, tc.kind)
			}
		})
	}
}

func Test400RuleDistinguishesPolicyFromModelSuccess(t *testing.T) {
	for _, tc := range []struct {
		name, rule string
		status     int
		body, kind string
	}{
		{"codex request", Rule400, 400, codex400, "policy_success"},
		{"other API request error", Rule400, 400, `{"error":{"type":"invalid_request_error","message":"invalid request"}}`, "policy_success"},
		{"model-only rule", Model200, 400, codex400, "fatal"},
		{"model response", Rule400, 200, completed, "success"},
		{"capacity", Rule400, 500, busyResponse, "busy"},
		{"invalid key in 400", Rule400, 400, `{"error":{"code":"invalid_api_key"}}`, "fatal"},
		{"auth type in 400", Rule400, 400, `{"error":{"type":"authentication_error"}}`, "fatal"},
		{"permission in 400", Rule400, 400, `{"error":{"code":"permission_denied"}}`, "fatal"},
		{"quota in 400", Rule400, 400, `{"error":{"code":"insufficient_quota"}}`, "fatal"},
		{"balance in 400", Rule400, 400, `{"error":{"message":"余额不足"}}`, "fatal"},
		{"auth status", Rule400, 401, codex400, "fatal"},
		{"permission status", Rule400, 403, `{"error":{"code":"rate_limit_exceeded"}}`, "fatal"},
		{"rate limit in 400", Rule400, 400, `{"error":{"code":"rate_limit_exceeded"}}`, "limited"},
		{"rate limit status", Rule400, 429, codex400, "limited"},
		{"empty object", Rule400, 400, `{}`, "fatal"},
		{"empty error", Rule400, 400, `{"error":{}}`, "fatal"},
		{"proxy HTML", Rule400, 400, `<html>Bad Request</html>`, "fatal"},
		{"truncated JSON", Rule400, 400, strings.TrimSuffix(codex400, "}"), "fatal"},
		{"invalid suffix", Rule400, 400, codex400 + "broken", "fatal"},
	} {
		t.Run(tc.name, func(t *testing.T) {
			got := ParseResponse(tc.status, "application/json", []byte(tc.body), tc.rule)
			if got.Kind != tc.kind || got.HTTP != tc.status {
				t.Fatalf("got %+v, want %s", got, tc.kind)
			}
			if tc.kind == "policy_success" && !strings.Contains(got.Detail, "本次未取得模型输出") {
				t.Fatal("policy match was presented as a valid model response")
			}
		})
	}
}

func TestAdmissionRuleDefaultsAndValidation(t *testing.T) {
	c := Defaults()
	if c.AdmissionRule != Rule400 || c.Public().AdmissionRule != Rule400 {
		t.Fatal("400 rule is not the visible default")
	}
	c.AdmissionRule = ""
	if err := c.Validate(); err != nil || c.AdmissionRule != Rule400 {
		t.Fatal("legacy settings did not select the 400 rule", err)
	}
	c.AdmissionRule = Model200
	if err := c.Validate(); err != nil {
		t.Fatal(err)
	}
	c.AdmissionRule = "unknown"
	if err := c.Validate(); err == nil {
		t.Fatal("unknown rule accepted")
	}
}

func TestProbeRequestAndConnectionReuse(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		if r.URL.Path != "/v1/responses" || r.Method != "POST" || r.Header.Get("Authorization") != "Bearer TOKEN" ||
			!strings.Contains(string(body), `"model":"gpt-6-astra"`) {
			t.Error("unexpected request shape")
		}
		w.Header().Set("Content-Type", "text/event-stream")
		fmt.Fprintf(w, "data: {\"type\":\"response.completed\",\"response\":%s}\n\n", completed)
	}))
	defer server.Close()
	c := Defaults()
	c.BaseURL = server.URL + "/v1"
	p, closeTransport := NewProbe(c)
	defer closeTransport()
	for i := 0; i < 3; i++ {
		r := p(context.Background(), Channel{Key: "TOKEN"})
		if r.Kind != "success" || (i > 0 && !r.Reused) {
			t.Fatalf("request %d: %+v", i, r)
		}
	}
}

func TestProbeCancellationAndRedirect(t *testing.T) {
	t.Run("cancel", func(t *testing.T) {
		started := make(chan struct{})
		server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			_, _ = io.Copy(io.Discard, r.Body)
			close(started)
			<-r.Context().Done()
		}))
		defer server.Close()
		c := Defaults()
		c.BaseURL = server.URL
		p, cleanup := NewProbe(c)
		defer cleanup()
		ctx, cancel := context.WithCancel(context.Background())
		defer cancel()
		result := make(chan Result, 1)
		go func() { result <- p(ctx, Channel{Key: "TOKEN"}) }()
		select {
		case <-started:
		case <-time.After(3 * time.Second):
			t.Fatal("request did not start")
		}
		cancel()
		select {
		case got := <-result:
			if got.Kind != "cancelled" {
				t.Fatalf("%+v", got)
			}
		case <-time.After(time.Second):
			t.Fatal("cancel did not release request")
		}
	})
	t.Run("redirect", func(t *testing.T) {
		server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
			w.Header().Set("Location", "https://HOST/responses")
			w.WriteHeader(307)
		}))
		defer server.Close()
		c := Defaults()
		c.BaseURL = server.URL
		p, cleanup := NewProbe(c)
		defer cleanup()
		if r := p(context.Background(), Channel{Key: "TOKEN"}); r.HTTP != 307 || r.Kind != "fatal" {
			t.Fatalf("%+v", r)
		}
	})
}

func TestRetryAfter(t *testing.T) {
	now := time.Now().UTC().Truncate(time.Second)
	if ParseRetryAfter("9", now) != 9*time.Second || ParseRetryAfter(now.Add(12*time.Second).Format(http.TimeFormat), now) != 12*time.Second || ParseRetryAfter("invalid", now) != 0 {
		t.Fatal("Retry-After parsing")
	}
}

func TestPublicConfigHidesCredentials(t *testing.T) {
	c := Defaults()
	c.Channels = []Channel{{ID: "a", Name: "A", Key: "sk-placeholder-secret"}}
	c.Mail.Password = "mail-secret"
	p := c.Public()
	if p.Channels[0].Key != "" || p.Mail.Password != "" || !p.Mail.HasPassword || c.Channels[0].Key == "" {
		t.Fatal("secret isolation")
	}
}

func TestInvalidResponsesExplainsBothRulesWithoutExposingKey(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = io.Copy(io.Discard, r.Body)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(400)
		fmt.Fprint(w, `{"error":{"code":"invalid_responses_request","message":"invalid codex request; credential=TOKEN"}}`)
	}))
	defer server.Close()
	for _, rule := range []string{Model200, Rule400} {
		t.Run(rule, func(t *testing.T) {
			c := Defaults()
			c.BaseURL, c.AdmissionRule = server.URL, rule
			probe, closeTransport := NewProbe(c)
			defer closeTransport()
			r := probe(context.Background(), Channel{Key: "TOKEN"})
			kind, detail := "fatal", "Key 可用性尚未确认"
			if rule == Rule400 {
				kind, detail = "policy_success", "命中 400 规则"
			}
			if r.Kind != kind || r.Code != "invalid_responses_request" || !strings.Contains(r.Detail, "invalid codex request") || strings.Contains(r.Detail, "TOKEN") || !strings.Contains(r.Detail, detail) {
				t.Fatalf("request classification or redaction: %+v", r)
			}
		})
	}
}

func TestErrorDetailIsRedactedBeforeTruncation(t *testing.T) {
	key := strings.Repeat("PRIVATE", 50)
	r := safeErrorDetail("reason: "+key+"\nBearer another-secret sk-test-placeholder-token "+strings.Repeat("文", 500), key)
	if strings.Contains(r, "PRIVATE") || strings.Contains(r, "another-secret") || strings.Contains(r, "sk-test") || strings.Contains(r, "\n") || len([]rune(r)) > 321 {
		t.Fatal("error detail contains credentials, controls, or exceeds its display budget")
	}
}
