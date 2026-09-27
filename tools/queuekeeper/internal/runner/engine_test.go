package runner

import (
	"context"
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
	e := fixtureEngine()
	j := e.jobs[0]
	var cancelled bool
	old := &work{id: 100, jobID: "a", epoch: 1, cancel: func() { cancelled = true }}
	e.flight[old.id] = old
	j.view.Pending++
	finish(e, 0, Result{Kind: "success"})
	e.accept(reply{old, Result{Kind: "fatal", HTTP: 401}})
	if !cancelled || j.view.State != "keeping_alive" || !j.active || j.view.Pending != 0 {
		t.Fatalf("%+v", j.view)
	}
	if e.jobs[1].admitted || e.jobs[1].view.State != "queuing" {
		t.Fatal("keys share admission state")
	}
	finish(e, 0, Result{Kind: "success"})
	if j.view.Cycles != 1 {
		t.Fatal("keepalive created duplicate admission notification")
	}
}

func TestKeepaliveBusyRequeuesButNetworkFailureDoesNotInventAdmissionLoss(t *testing.T) {
	e := fixtureEngine()
	finish(e, 0, Result{Kind: "success"})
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
	finish(e, 0, Result{Kind: "success"})
	if e.jobs[0].view.Cycles != 2 {
		t.Fatal("re-admission missing")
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
