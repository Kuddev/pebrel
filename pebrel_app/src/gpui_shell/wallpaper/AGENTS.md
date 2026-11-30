# Wallpaper resources

- `image_loader.rs` owns file/decode/output budgets and serialized preparation;
  runtime and draft preview callers reuse it rather than creating another decoder policy.
- No renderer callback reads a file, parses settings, decodes images, or waits on a mutex.
- Preview resources belong to their editor entity. Keep generation cancellation,
  latest-source coalescing, and owned-cache retirement on release; borrowed runtime
  images retain their original owner.
- Bounds, alpha, and channel order must remain consistent with the shared wallpaper layout.
- Resource/lifecycle rationale: [bounded draft preview](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-10-02-draft-background-preview.md).
- Tab-region alpha and the single native-backdrop boundary: [tab bar material](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-10-24-tab-bar-material.md).
- Shared GIF clock, per-window admission, and image atlas retirement: [portable GIF presentation](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-11-29-portable-gif-presentation.md).
- Linux H.264 uses the [system codec worker](../../../../architecture/notes/pebrel_app/platform/background_media/2026-11-29-linux-h264-wallpaper.md).
- Shared static wallpaper composition and bounded Settings Mica: [shared glass](../../../../architecture/notes/pebrel_app/gpui_shell/wallpaper/2026-11-22-shared-glass-composition.md).
