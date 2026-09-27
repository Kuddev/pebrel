package runner

import (
	"context"
	"strings"
	"sync/atomic"
	"testing"
	"time"
)

func fixtureEngine() *Engine {
	c := Defaults()
	c.Channels = []Channel{{ID: "a", Name: "A", Key: "TOKEN_A"}, {ID: "b", Name: "B", Key: "TOKEN_B"}}
	e := &Engine{ctx: context.Background(), flight: map[uint64]*work{}, Events: make(chan Event, 256)}
	e.configure(c, nil, nil)
	for _, j := range e.jobs {
		j.active, j.epoch = true, 1
		j.view.State = "queuing"
	}
	return e
}

func finish(e *Engine, index int, r Result) {
	j := e.jobs[index]
	e.serial++
	w := &work{id: e.serial, jobID: j.channel.ID, epoch: j.epoch, cancel: func() {}}
	e.flight[w.id] = w
	j.view.Pending++
	e.accept(reply{w, r})
}

func TestAdmissionCancelsAndIgnoresStaleQueueReply(t *testing.T) {
	for _, kind := range []string{"success", "policy_success"} {
		t.Run(kind, func(t *testing.T) {
			e := fixtureEngine()
			j := e.jobs[0]
			var cancelled bool
			old := &work{id: 100, jobID: "a", epoch: 1, cancel: func() { cancelled = true }}
			e.flight[old.id] = old
			j.view.Pending++
			finish(e, 0, Result{Kind: kind})
			e.accept(reply{old, Result{Kind: "fatal", HTTP: 401}})
			if !cancelled || j.view.State != "keeping_alive" || !j.active || j.view.Pending != 0 {
				t.Fatalf("%+v", j.view)
			}
			if e.jobs[1].admitted || e.jobs[1].view.State != "queuing" {
				t.Fatal("keys share admission state")
			}
			finish(e, 0, Result{Kind: kind})
			if j.view.Cycles != 1 {
				t.Fatal("keepalive created duplicate admission notification")
			}
			admitted := 0
			for _, event := range e.events {
				if event.Kind == "admitted" {
					admitted++
					if kind == "policy_success" && (!strings.Contains(event.Message, "400 规则成功") || strings.Contains(event.Message, "200 模型验证成功")) {
						t.Fatal("policy notification misstates model evidence")
					}
				}
			}
			if admitted != 1 || j.next.Sub(j.view.LastSuccessAt) != 2*time.Second {
				t.Fatal("admission notification count or seconds-based keepalive changed")
			}
			if kind == "policy_success" && (j.view.PolicySuccesses != 2 || j.view.Successes != 0 || j.view.SuccessKind != "http_400_policy") {
				t.Fatalf("policy matches counted as model responses: %+v", j.view)
			}
		})
	}
}

func TestKeepaliveBusyRequeuesButNetworkFailureDoesNotInventAdmissionLoss(t *testing.T) {
	for _, kind := range []string{"success", "policy_success"} {
		t.Run(kind, func(t *testing.T) {
			e := fixtureEngine()
			finish(e, 0, Result{Kind: kind})
			finish(e, 0, Result{Kind: "retry"})
			if !e.jobs[0].admitted || e.jobs[0].view.State != "recovering" {
				t.Fatal("network transition")
			}
			for i := 0; i < 3; i++ {
				finish(e, 0, Result{Kind: "busy"})
			}
			if e.jobs[0].admitted || e.jobs[0].view.State != "queuing" {
				t.Fatal("busy transition")
			}
			if e.jobs[0].view.SuccessKind != "" {
				t.Fatal("requeue retained current admission evidence")
			}
			finish(e, 0, Result{Kind: kind})
			if e.jobs[0].view.Cycles != 2 {
				t.Fatal("re-admission missing")
			}
		})
	}
}

func TestPolicyKeepaliveTracksActualModelResponsesSeparately(t *testing.T) {
	e := fixtureEngine()
	finish(e, 0, Result{Kind: "policy_success", HTTP: 400})
	finish(e, 0, Result{Kind: "success", HTTP: 200})
	v := e.jobs[0].view
	if v.SuccessKind != "model_response" || v.Successes != 1 || v.PolicySuccesses != 1 || v.Cycles != 1 {
		t.Fatalf("model evidence transition: %+v", v)
	}
	finish(e, 0, Result{Kind: "policy_success", HTTP: 400})
	v = e.jobs[0].view
	if v.SuccessKind != "http_400_policy" || v.Successes != 1 || v.PolicySuccesses != 2 || v.Cycles != 1 {
		t.Fatalf("latest policy response misrepresents model availability: %+v", v)
	}
	finish(e, 0, Result{Kind: "fatal", HTTP: 401})
	if e.jobs[0].active || e.jobs[0].admitted || e.jobs[0].view.State != "failed" {
		t.Fatal("policy keepalive continued after authentication failure")
	}
}

func TestKeepalivePriorityAndGlobalRetryAfter(t *testing.T) {
	e := fixtureEngine()
	e.jobs[0].view.LastSentAt = time.Now().Add(-time.Hour)
	e.jobs[1].admitted = true
	if candidate, _ := e.choose(time.Now()); candidate != e.jobs[1] {
		t.Fatal("keepalive starved")
	}
	finish(e, 0, Result{Kind: "limited", RetryAfter: 30 * time.Second})
	if candidate, delay := e.choose(time.Now()); candidate != nil || delay < 29*time.Second {
		t.Fatal("Retry-After not global")
	}
}

func waitUntil(t *testing.T, condition func() bool) {
	t.Helper()
	deadline := time.Now().Add(4 * time.Second)
	for time.Now().Before(deadline) {
		if condition() {
			return
		}
		time.Sleep(2 * time.Millisecond)
	}
	t.Fatal("state transition timed out")
}

func TestConcurrentKeysPacingAndShutdown(t *testing.T) {
	c := Defaults()
	c.Channels = []Channel{{ID: "a", Name: "A", Key: "TOKEN_A"}, {ID: "b", Name: "B", Key: "TOKEN_B"}}
	c.TotalRPS, c.KeyRPS, c.MaxInflight = 20, 12, 2
	var inflight, peak, total atomic.Int32
	p := func(ctx context.Context, _ Channel) Result {
		n := inflight.Add(1)
		defer inflight.Add(-1)
		for old := peak.Load(); n > old && !peak.CompareAndSwap(old, n); old = peak.Load() {
		}
		total.Add(1)
		select {
		case <-time.After(80 * time.Millisecond):
			return Result{Kind: "busy"}
		case <-ctx.Done():
			return Result{Kind: "cancelled"}
		}
	}
	e := New(c, p, nil)
	defer e.Close()
	start := time.Now()
	if err := e.Start(""); err != nil {
		t.Fatal(err)
	}
	waitUntil(t, func() bool { return total.Load() >= 8 })
	if total.Load() > int32(time.Since(start).Seconds()*c.TotalRPS)+2 || peak.Load() > 2 {
		t.Fatal("global pacing or concurrency exceeded")
	}
	s := e.Snapshot()
	if s.Channels[0].Requests < 2 || s.Channels[1].Requests < 2 {
		t.Fatal("key starvation")
	}
	e.Stop("")
	waitUntil(t, func() bool { return !e.Busy() })
	before := total.Load()
	e.Close()
	e.Log("late", "notification finishing after engine close")
	if inflight.Load() != 0 || total.Load() != before {
		t.Fatal("worker survived stop")
	}
}
