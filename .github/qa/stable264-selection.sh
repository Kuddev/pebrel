#!/usr/bin/env bash
set -euo pipefail
app=io.github.kuddev.pebrel.mobile.preview
case_name=io.github.kuddev.pebrel.mobile.GhosttyEngineTest#wordLineCopyAndTapAwayUseRealDeviceTouchEvents
adb install "$RUNNER_TEMP/formal-android/Pebrel-v2.6.4-android-universal-preview.apk"
adb install "$RUNNER_TEMP/selection-test.apk"
runner=$(adb shell pm list instrumentation | tr -d '\r' | sed -n "s/^instrumentation:\([^ ]*\) (target=$app)$/\1/p")
test -n "$runner"
result=0
for attempt in 1 2 3; do
    out="selection-evidence/pass-$attempt"
    mkdir -p "$out"
    adb shell pm clear "$app"
    adb shell appops set --uid "$app" MANAGE_EXTERNAL_STORAGE allow
    adb shell pm grant "$app" android.permission.POST_NOTIFICATIONS
    adb logcat -c
    adb shell am instrument -w -r -e class "$case_name" "$runner" > "$out/instrumentation.txt" || result=1
    adb pull "/sdcard/Android/data/$app/files/e2e" "$out/frames" || result=1
    if ! test -s "$out/frames/selection-baseline-rows.json"; then result=1; fi
    if ! jq -e '.draws > 0 and (.transitions|length) > 0' "$out/frames/selection-copy-predraw.json" >/dev/null; then result=1; fi
    adb logcat -d -s FrameTracker InsetsController UiObject2 TestRunner > "$out/ui-events.txt"
    if ! grep -Eq '^OK \(1 test\)' "$out/instrumentation.txt"; then
        result=1
    fi
done
exit "$result"
