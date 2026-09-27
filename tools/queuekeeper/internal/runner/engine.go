package runner

import (
	"context"
	"errors"
	"fmt"
	"sync"
	"time"
)

type Event struct {
	ID      uint64    `json:"id"`
	At      time.Time `json:"at"`
	Kind    string    `json:"kind"`
	Channel string    `json:"channel"`
	Message string    `json:"message"`
}

type View struct {
	ID                string    `json:"id"`
	Name              string    `json:"name"`
	Masked            string    `json:"masked"`
	State             string    `json:"state"`
	Requests          uint64    `json:"requests"`
	QueueRequests     uint64    `json:"queueRequests"`
	KeepaliveRequests uint64    `json:"keepaliveRequests"`
	Successes         uint64    `json:"successes"`
	PolicySuccesses   uint64    `json:"policySuccesses"`
	SuccessKind       string    `json:"successKind"`
	Cycles            uint64    `json:"cycles"`
	Reused            uint64    `json:"reused"`
	RPS               float64   `json:"rps"`
	LatencyMS         float64   `json:"latencyMs"`
	NextSeconds       float64   `json:"nextSeconds"`
	HTTP              int       `json:"http"`
	Pending           int       `json:"pending"`
	Code              string    `json:"code"`
	Detail            string    `json:"detail"`
	StartedAt         time.Time `json:"startedAt"`
	LastSentAt        time.Time `json:"lastSentAt"`
	LastSuccessAt     time.Time `json:"lastSuccessAt"`
}

type Snapshot struct {
	Channels        []View  `json:"channels"`
	Events          []Event `json:"events"`
	Running         int     `json:"running"`
	Inflight        int     `json:"inflight"`
	DroppedEvents   uint64  `json:"droppedEvents"`
	CooldownSeconds float64 `json:"cooldownSeconds"`
}

type bucket struct {
	second int64
	count  uint64
}
type job struct {
	channel          Channel
	view             View
	active, admitted bool
	epoch            uint64
	next, deadline   time.Time
	failures, busy   int
	counts           [60]bucket
}

type work struct {
	id                   uint64
	jobID                string
	epoch                uint64
	keepalive, preempted bool
	cancel               context.CancelFunc
}
type reply struct {
	work   *work
	result Result
}

type Engine struct {
	mu                       sync.Mutex
	config                   Config
	probe                    Probe
	closeTransport           func()
	jobs                     []*job
	flight                   map[uint64]*work
	nextSend, cooldown       time.Time
	serial, eventID, dropped uint64
	events                   []Event
	Events                   chan Event
	ctx                      context.Context
	cancel                   context.CancelFunc
	wake                     chan struct{}
	results                  chan reply
	done                     chan struct{}
	workers                  sync.WaitGroup
	closed                   bool
}

func New(c Config, probe Probe, closeTransport func()) *Engine {
	ctx, cancel := context.WithCancel(context.Background())
	e := &Engine{ctx: ctx, cancel: cancel, wake: make(chan struct{}, 1), results: make(chan reply, 128),
		done: make(chan struct{}), Events: make(chan Event, 256), flight: map[uint64]*work{}}
	e.configure(c, probe, closeTransport)
	go e.loop()
	return e
}

func (e *Engine) configure(c Config, probe Probe, cleanup func()) {
	e.config, e.probe, e.closeTransport = c, probe, cleanup
	e.jobs = nil
	for _, ch := range c.Channels {
		e.jobs = append(e.jobs, &job{channel: ch, view: View{ID: ch.ID, Name: ch.Name, Masked: Mask(ch.Key), State: "idle"}})
	}
	e.nextSend, e.cooldown = time.Time{}, time.Time{}
}

func (e *Engine) Configure(c Config, probe Probe, cleanup func()) error {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.ctx.Err() != nil {
		return errors.New("程序正在退出")
	}
	if e.busy() {
		return errors.New("请先停止任务，再修改连接或渠道设置")
	}
	if e.closeTransport != nil {
		e.closeTransport()
	}
	e.configure(c, probe, cleanup)
	e.signal()
	return nil
}

func (e *Engine) busy() bool {
	if len(e.flight) > 0 {
		return true
	}
	for _, j := range e.jobs {
		if j.active {
			return true
		}
	}
	return false
}

func (e *Engine) Busy() bool {
	e.mu.Lock()
	defer e.mu.Unlock()
	return e.busy()
}

func (e *Engine) signal() {
	select {
	case e.wake <- struct{}{}:
	default:
	}
}

func (e *Engine) event(kind, name, message string) {
	if e.closed {
		return
	}
	e.eventID++
	row := Event{e.eventID, time.Now(), kind, name, message}
	e.events = append(e.events, row)
	if len(e.events) > 150 {
		e.events = append([]Event(nil), e.events[len(e.events)-150:]...)
	}
	select {
	case e.Events <- row:
	default:
		e.dropped++
	}
}

func (e *Engine) Log(kind, message string) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.event(kind, "", message)
}

func (e *Engine) Start(id string) error {
	e.mu.Lock()
	defer e.mu.Unlock()
	if e.ctx.Err() != nil {
		return errors.New("程序正在退出")
	}
	if len(e.jobs) == 0 {
		return errors.New("请先添加 API Key")
	}
	found := id == ""
	for _, j := range e.jobs {
		if id != "" && j.channel.ID != id {
			continue
		}
		found = true
		if j.active || j.view.Pending > 0 {
			continue
		}
		j.active, j.admitted, j.epoch = true, false, j.epoch+1
		j.view.State, j.view.StartedAt = "queuing", time.Now()
		j.view.Detail, j.view.Code, j.view.HTTP = "等待发送", "", 0
		j.view.SuccessKind = ""
		j.next, j.deadline, j.failures, j.busy = time.Time{}, time.Time{}, 0, 0
		j.counts = [60]bucket{}
		if e.config.DurationHours > 0 {
			j.deadline = time.Now().Add(time.Duration(e.config.DurationHours * float64(time.Hour)))
		}
		e.event("started", j.channel.Name, "开始排队")
	}
	if !found {
		return errors.New("渠道不存在")
	}
	e.signal()
	return nil
}

func (e *Engine) cancelJob(j *job) {
	j.epoch++
	for _, w := range e.flight {
		if w.jobID == j.channel.ID {
			w.cancel()
		}
	}
}

func (e *Engine) stopJob(j *job, reason string) {
	j.active, j.admitted = false, false
	e.cancelJob(j)
	j.view.State, j.view.Detail = "stopped", reason
	if j.view.Pending > 0 {
		j.view.State = "stopping"
	}
	e.event("stopped", j.channel.Name, reason)
}

func (e *Engine) Stop(id string) {
	e.mu.Lock()
	defer e.mu.Unlock()
	for _, j := range e.jobs {
		if (id == "" || id == j.channel.ID) && j.active {
			e.stopJob(j, "已停止排队与保活")
		}
	}
	e.signal()
}

func (e *Engine) Close() { e.cancel(); <-e.done }

func (e *Engine) Snapshot() Snapshot {
	e.mu.Lock()
	defer e.mu.Unlock()
	now := time.Now()
	s := Snapshot{Channels: []View{}, Events: append([]Event{}, e.events...), Inflight: len(e.flight), DroppedEvents: e.dropped,
		CooldownSeconds: max(0, e.cooldown.Sub(now).Seconds())}
	for _, j := range e.jobs {
		v := j.view
		v.NextSeconds = max(0, max(j.next.Sub(now), e.cooldown.Sub(now)).Seconds())
		var count uint64
		for _, b := range j.counts {
			if now.Unix()-b.second < 60 {
				count += b.count
			}
		}
		v.RPS = float64(count) / min(60, max(1, now.Sub(v.StartedAt).Seconds()))
		if j.active {
			s.Running++
		} else {
			v.NextSeconds = 0
		}
		s.Channels = append(s.Channels, v)
	}
	return s
}

func (e *Engine) choose(now time.Time) (*job, time.Duration) {
	wait := time.Hour
	var candidate *job
	for _, j := range e.jobs {
		if !j.active {
			continue
		}
		if !j.deadline.IsZero() {
			if !now.Before(j.deadline) {
				e.stopJob(j, "已到设定运行时限")
				continue
			}
			wait = min(wait, j.deadline.Sub(now))
		}
		limit := e.config.Concurrency
		if j.admitted {
			limit = 1
		}
		if j.view.Pending >= limit {
			continue
		}
		due := max(j.next.Sub(now), e.cooldown.Sub(now), e.nextSend.Sub(now))
		wait = min(wait, max(time.Millisecond, due))
		if due > 0 {
			continue
		}
		if candidate == nil || (j.admitted && !candidate.admitted) ||
			(j.admitted == candidate.admitted && j.view.LastSentAt.Before(candidate.view.LastSentAt)) {
			candidate = j
		}
	}
	return candidate, wait
}

func (e *Engine) dispatch(j *job, now time.Time) {
	e.serial++
	ctx, cancel := context.WithCancel(e.ctx)
	w := &work{id: e.serial, jobID: j.channel.ID, epoch: j.epoch, keepalive: j.admitted, cancel: cancel}
	e.flight[w.id] = w
	j.view.Pending++
	j.view.Requests++
	if j.admitted {
		j.view.KeepaliveRequests++
	} else {
		j.view.QueueRequests++
	}
	j.view.LastSentAt = now
	b := &j.counts[now.Unix()%60]
	if b.second != now.Unix() {
		*b = bucket{second: now.Unix()}
	}
	b.count++
	j.next = now.Add(time.Duration(float64(time.Second) / e.config.KeyRPS))
	e.nextSend = now.Add(time.Duration(float64(time.Second) / e.config.TotalRPS))
	probe, channel := e.probe, j.channel
	e.workers.Add(1)
	go func() {
		defer e.workers.Done()
		defer cancel()
		r := probe(ctx, channel)
		select {
		case e.results <- reply{w, r}:
		case <-e.ctx.Done():
		}
	}()
}

func (e *Engine) accept(reply reply) {
	e.mu.Lock()
	defer e.mu.Unlock()
	w, r := reply.work, reply.result
	delete(e.flight, w.id)
	var j *job
	for _, item := range e.jobs {
		if item.channel.ID == w.jobID {
			j = item
			break
		}
	}
	if j == nil {
		return
	}
	j.view.Pending--
	if j.view.Pending == 0 && j.view.State == "stopping" {
		j.view.State = "stopped"
	}
	// 被取消的旧排队请求不再拥有新一轮保活状态的写权限。
	if !j.active || w.epoch != j.epoch || w.preempted || r.Kind == "cancelled" {
		return
	}
	now := time.Now()
	j.view.HTTP, j.view.Code, j.view.Detail = r.HTTP, r.Code, r.Detail
	j.view.LatencyMS = float64(r.Latency) / float64(time.Millisecond)
	if r.Reused {
		j.view.Reused++
	}
	if r.RetryAfter > 0 {
		e.cooldown = maxTime(e.cooldown, now.Add(r.RetryAfter))
	}
	switch r.Kind {
	case "success", "policy_success":
		admission := "200 模型验证成功"
		if r.Kind == "policy_success" {
			j.view.PolicySuccesses++
			j.view.SuccessKind = "http_400_policy"
			admission = "400 规则成功（本次未取得模型输出）"
		} else {
			j.view.Successes++
			j.view.SuccessKind = "model_response"
		}
		j.view.LastSuccessAt = now
		j.failures, j.busy = 0, 0
		if !j.admitted {
			j.admitted = true
			j.view.Cycles++
			e.cancelJob(j)
			e.event("admitted", j.channel.Name, fmt.Sprintf("%s，进入 %.2g 秒保活", admission, e.config.KeepaliveSeconds))
		}
		j.view.State = "keeping_alive"
		j.next = now.Add(time.Duration(e.config.KeepaliveSeconds * float64(time.Second)))
	case "busy":
		j.failures = 0
		if j.admitted {
			j.busy++
			j.view.State = "recovering"
			j.next = now.Add(min(time.Second, time.Duration(e.config.KeepaliveSeconds*float64(time.Second))))
			if j.busy >= 3 {
				j.admitted, j.view.State = false, "queuing"
				j.view.SuccessKind = ""
				e.cancelJob(j)
				e.event("requeued", j.channel.Name, "连续三次容量失败，重新排队")
			}
		}
	case "fatal":
		j.active, j.admitted, j.view.State = false, false, "failed"
		e.cancelJob(j)
		e.event("failed", j.channel.Name, r.Detail+" · "+r.Code)
	default:
		j.failures++
		j.busy = 0
		delay := time.Second * time.Duration(1<<min(j.failures-1, 5))
		if r.HTTP == 200 {
			delay = max(delay, 10*time.Second)
		}
		if r.Kind == "limited" {
			e.cooldown = maxTime(e.cooldown, now.Add(delay))
		}
		j.next = now.Add(delay)
		if j.admitted {
			j.view.State = "recovering"
		}
		if j.failures == 1 {
			e.event("retry", j.channel.Name, r.Detail+" · "+r.Code)
		}
	}
}

func maxTime(a, b time.Time) time.Time {
	if a.After(b) {
		return a
	}
	return b
}

func (e *Engine) loop() {
	defer close(e.done)
	timer := time.NewTimer(time.Hour)
	defer timer.Stop()
	for {
		e.mu.Lock()
		candidate, wait := e.choose(time.Now())
		if candidate != nil && e.ctx.Err() == nil {
			if len(e.flight) < e.config.MaxInflight {
				e.dispatch(candidate, time.Now())
			} else if candidate.admitted {
				// 保活到期时抢占一个排队请求，避免满载的排队流量饿死已入场渠道。
				for _, w := range e.flight {
					if !w.keepalive && !w.preempted {
						w.preempted = true
						w.cancel()
						break
					}
				}
			}
			wait = max(time.Millisecond, time.Duration(float64(time.Second)/e.config.TotalRPS))
		}
		e.mu.Unlock()
		timer.Reset(wait)
		select {
		case <-e.ctx.Done():
			e.mu.Lock()
			for _, j := range e.jobs {
				if j.active {
					e.stopJob(j, "程序退出，已停止")
				}
			}
			e.mu.Unlock()
			e.workers.Wait()
			if e.closeTransport != nil {
				e.closeTransport()
			}
			e.mu.Lock()
			e.closed = true
			close(e.Events)
			e.mu.Unlock()
			return
		case reply := <-e.results:
			e.accept(reply)
		case <-e.wake:
		case <-timer.C:
		}
	}
}
