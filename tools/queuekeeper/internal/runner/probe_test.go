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
			if got := ParseResponse(tc.status, tc.contentType, []byte(tc.body)); got.Kind != tc.kind {
				t.Fatalf("got %+v, want %s", got, tc.kind)
			}
		})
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

func TestInvalidResponsesExplainsRequestFailureWithoutExposingKey(t *testing.T) {
	server := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = io.Copy(io.Discard, r.Body)
		w.Header().Set("Content-Type", "application/json")
		w.WriteHeader(400)
		fmt.Fprint(w, `{"error":{"code":"invalid_responses_request","message":"Unsupported parameter: max_output_tokens; credential=TOKEN"}}`)
	}))
	defer server.Close()
	c := Defaults()
	c.BaseURL = server.URL
	probe, closeTransport := NewProbe(c)
	defer closeTransport()
	r := probe(context.Background(), Channel{Key: "TOKEN"})
	if r.Kind != "fatal" || r.Code != "invalid_responses_request" || !strings.Contains(r.Detail, "Unsupported parameter") || strings.Contains(r.Detail, "TOKEN") {
		t.Fatalf("request error classification or redaction: %+v", r)
	}
	if !strings.Contains(r.Detail, "Key 可用性尚未确认") {
		t.Fatal("400 must describe a request failure rather than an invalid key")
	}
}

func TestErrorDetailIsRedactedBeforeTruncation(t *testing.T) {
	key := strings.Repeat("PRIVATE", 50)
	r := safeErrorDetail("reason: "+key+"\nBearer another-secret sk-test-placeholder-token "+strings.Repeat("文", 500), key)
	if strings.Contains(r, "PRIVATE") || strings.Contains(r, "another-secret") || strings.Contains(r, "sk-test") || strings.Contains(r, "\n") || len([]rune(r)) > 321 {
		t.Fatal("error detail contains credentials, controls, or exceeds its display budget")
	}
}
