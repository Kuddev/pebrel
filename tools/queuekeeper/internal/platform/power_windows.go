package platform

import (
	"context"
	"runtime"
	"time"

	"golang.org/x/sys/windows"
)

// Windows 的执行状态属于调用线程；固定线程保证停止任务和退出时释放的是同一个请求。
func KeepAwake(ctx context.Context, enabled func() bool, log func(string, string)) {
	runtime.LockOSThread()
	defer runtime.UnlockOSThread()
	setState := windows.NewLazySystemDLL("kernel32.dll").NewProc("SetThreadExecutionState")
	const continuous = 0x80000000
	const systemRequired = 0x00000001
	defer setState.Call(continuous)
	ticker := time.NewTicker(time.Second)
	defer ticker.Stop()
	active := false
	for {
		want := enabled()
		if want != active {
			flags := uintptr(continuous)
			if want {
				flags |= systemRequired
			}
			result, _, _ := setState.Call(flags)
			if result == 0 {
				log("power_error", "Windows 未接受防休眠请求")
			} else {
				active = want
			}
		}
		select {
		case <-ctx.Done():
			return
		case <-ticker.C:
		}
	}
}
