package notify

import (
	"context"
	"errors"
	"fmt"
	"runtime"
	"strings"
	"sync"

	"github.com/go-ole/go-ole"
	wails "github.com/wailsapp/wails/v2/pkg/runtime"
	"golang.org/x/sys/windows"
	"queuekeeper/internal/runner"
)

type notice struct {
	event  runner.Event
	mail   runner.MailConfig
	result chan error
}

type Service struct {
	ctx           context.Context
	cancel        context.CancelFunc
	desktop, mail chan notice
	wg            sync.WaitGroup
	log           func(string, string)
}

func New(parent, window context.Context, log func(string, string)) *Service {
	ctx, cancel := context.WithCancel(parent)
	s := &Service{ctx: ctx, cancel: cancel, desktop: make(chan notice, 64), mail: make(chan notice, 64), log: log}
	s.wg.Add(2)
	go func() {
		defer s.wg.Done()
		runtime.LockOSThread()
		defer runtime.UnlockOSThread()
		comErr := ole.CoInitializeEx(0, ole.COINIT_MULTITHREADED)
		if code, ok := comErr.(*ole.OleError); ok && code.Code() == 1 {
			comErr = nil
		}
		if comErr == nil {
			defer ole.CoUninitialize()
		}
		initialized := false
		winRTInitialized := false
		defer func() {
			if initialized {
				wails.CleanupNotifications(window)
			}
			if winRTInitialized {
				// S_FALSE 也是成功的初始化，需平衡依赖增加的 WinRT 引用计数。
				windows.NewLazySystemDLL("combase.dll").NewProc("RoUninitialize").Call()
			}
		}()
		s.worker(s.desktop, "系统通知", func(n notice) error {
			if comErr != nil {
				return fmt.Errorf("Windows 通知 COM 线程初始化失败：%w", comErr)
			}
			if !initialized {
				if err := wails.InitializeNotifications(window); err != nil {
					return fmt.Errorf("Windows 通知初始化失败：%w", err)
				}
				initialized = true
			}
			didInit, err := sendAfterWinRTInit(func() error {
				return wails.SendNotification(window, wails.NotificationOptions{ID: fmt.Sprint(n.event.ID), Title: "QueueKeeper · " + n.event.Channel, Body: n.event.Message})
			})
			winRTInitialized = winRTInitialized || didInit
			if err != nil {
				return fmt.Errorf("Windows 通知接口未接受请求：%w", err)
			}
			return nil
		})
	}()
	go func() {
		defer s.wg.Done()
		s.worker(s.mail, "SMTP 邮件", func(n notice) error { return SendMail(s.ctx, n.mail, n.event) })
	}()
	return s
}

func sendAfterWinRTInit(send func() error) (bool, error) {
	err := send()
	var code *ole.OleError
	// go-toast 2.0.3 在送达前把 RoInitialize 的 S_FALSE 当错误返回；此时尚未创建通知。
	// 只继续这个已核实的初始化分支，其他发送错误原样返回，避免重复推送。
	if errors.As(err, &code) && code.Code() == 1 && strings.HasPrefix(err.Error(), "RoInitialize:") {
		return true, send()
	}
	return false, err
}

func (s *Service) worker(queue <-chan notice, name string, send func(notice) error) {
	for {
		select {
		case <-s.ctx.Done():
			return
		case n := <-queue:
			if s.ctx.Err() != nil {
				return
			}
			err := send(n)
			if err == nil {
				s.log("notification", name+"接口已接受 · "+n.event.Channel)
			} else {
				s.log("notification_error", err.Error())
			}
			if n.result != nil {
				n.result <- err
			}
		}
	}
}

func (s *Service) enqueue(queue chan notice, n notice) error {
	if s.ctx.Err() != nil {
		return errors.New("通知服务正在退出")
	}
	select {
	case queue <- n:
		return nil
	default:
		return errors.New("通知队列已满，请稍后重试")
	}
}

func (s *Service) Submit(e runner.Event, c runner.Config) {
	if c.DesktopNotify {
		if err := s.enqueue(s.desktop, notice{event: e}); err != nil {
			s.log("notification_error", err.Error())
		}
	}
	if c.Mail.Enabled {
		if err := s.enqueue(s.mail, notice{event: e, mail: c.Mail}); err != nil {
			s.log("notification_error", err.Error())
		}
	}
}

func (s *Service) Test(kind string, c runner.Config, e runner.Event) error {
	n := notice{event: e, mail: c.Mail, result: make(chan error, 1)}
	queue := s.desktop
	if kind == "mail" {
		queue = s.mail
	} else if kind != "desktop" {
		return errors.New("未知通知类型")
	}
	if err := s.enqueue(queue, n); err != nil {
		return err
	}
	select {
	case err := <-n.result:
		return err
	case <-s.ctx.Done():
		return errors.New("通知服务已停止")
	}
}

func (s *Service) Close() { s.cancel(); s.wg.Wait() }
