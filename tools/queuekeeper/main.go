package main

import (
	"crypto/sha256"
	"embed"
	"flag"
	"fmt"
	"io/fs"
	"os"
	"path/filepath"

	"github.com/wailsapp/wails/v2"
	"github.com/wailsapp/wails/v2/pkg/options"
	"github.com/wailsapp/wails/v2/pkg/options/assetserver"
	windowsOptions "github.com/wailsapp/wails/v2/pkg/options/windows"
	"golang.org/x/sys/windows"
)

//go:embed frontend/index.html frontend/style.css frontend/app.js
var frontend embed.FS

//go:embed assets/queuekeeper.ico
var trayIcon []byte

func main() {
	dataDir := flag.String("data-dir", "", "Encrypted settings directory")
	home := flag.String("codex-home", "", "Local Codex configuration directory")
	flag.Parse()
	a, err := newApp(*dataDir, *home)
	if err != nil {
		startupError(err)
		return
	}
	defer a.close()
	assets, err := fs.Sub(frontend, "frontend")
	if err != nil {
		startupError(err)
		return
	}
	instance := sha256.Sum256([]byte(a.dataDir))
	err = wails.Run(&options.App{
		Title: "QueueKeeper · Codex 排队与保活", Width: 1240, Height: 850, MinWidth: 920, MinHeight: 650,
		BackgroundColour: options.NewRGB(246, 247, 249), AssetServer: &assetserver.Options{Assets: assets},
		OnStartup: a.startup, OnShutdown: a.shutdown, OnBeforeClose: a.beforeClose, Bind: []interface{}{a},
		Windows:            &windowsOptions.Options{WebviewUserDataPath: filepath.Join(a.dataDir, "webview"), IsZoomControlEnabled: true},
		SingleInstanceLock: &options.SingleInstanceLock{UniqueId: fmt.Sprintf("QueueKeeper-%x", instance[:12]), OnSecondInstanceLaunch: func(options.SecondInstanceData) { a.Show() }},
	})
	if err != nil {
		startupError(err)
	}
}

func startupError(err error) {
	fmt.Fprintln(os.Stderr, err)
	title, _ := windows.UTF16PtrFromString("QueueKeeper")
	message, _ := windows.UTF16PtrFromString("程序启动未完成：" + err.Error())
	_, _ = windows.MessageBox(0, message, title, windows.MB_OK|windows.MB_ICONERROR)
}
