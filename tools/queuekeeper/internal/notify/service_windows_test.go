package notify

import (
	"errors"
	"fmt"
	"testing"

	"github.com/go-ole/go-ole"
)

func TestDesktopInitializationDoesNotDuplicateDelivery(t *testing.T) {
	initDone := fmt.Errorf("RoInitialize: %w", ole.NewError(1))
	sendFailed := errors.New("notification delivery failed")
	for _, tt := range []struct {
		name        string
		first, next error
		calls       int
		initialized bool
		want        error
	}{
		{name: "normal delivery", calls: 1},
		{name: "S_FALSE before delivery", first: initDone, calls: 2, initialized: true},
		{name: "actual send error", first: sendFailed, calls: 1, want: sendFailed},
		{name: "failure after initialization", first: initDone, next: sendFailed, calls: 2, initialized: true, want: sendFailed},
	} {
		t.Run(tt.name, func(t *testing.T) {
			calls := 0
			initialized, err := sendAfterWinRTInit(func() error {
				calls++
				if calls == 1 {
					return tt.first
				}
				return tt.next
			})
			if calls != tt.calls || initialized != tt.initialized || !errors.Is(err, tt.want) {
				t.Fatalf("calls=%d initialized=%t err=%v", calls, initialized, err)
			}
		})
	}
	otherStage := fmt.Errorf("notifier.Show: %w", ole.NewError(1))
	calls := 0
	initialized, err := sendAfterWinRTInit(func() error { calls++; return otherStage })
	if calls != 1 || initialized || err != otherStage {
		t.Fatalf("non-initialization S_FALSE was retried: calls=%d initialized=%t err=%v", calls, initialized, err)
	}
}
