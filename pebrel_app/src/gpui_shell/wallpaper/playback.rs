//! App-owned video clock, one decoder source and independently retired window textures.
use crate::gpui_shell::wallpaper::budgets::{GlobalBudgets, gpu_budget};
use crate::platform::background_media as video;
use crate::platform::effect_activity::EffectActivity;
use gpui::{
    App, AppContext, Context, RenderImage, StreamImageBudget, StreamImageBudgets,
    StreamImageCompletion, StreamImageHandle, StreamImageLease, Subscription, Task, Window,
    WindowId,
};
use image::{Frame, RgbaImage};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub(super) struct Front {
    pub image: Arc<RenderImage>,
    pub sequence: u64,
    delay: Duration,
    _pixels: StreamImageLease,
}

impl Front {
    fn new(frame: video::Frame) -> anyhow::Result<Arc<Self>> {
        let pixels = RgbaImage::from_raw(frame.width, frame.height, frame.pixels)
            .ok_or_else(|| anyhow::anyhow!("invalid decoded wallpaper dimensions"))?;
        Ok(Arc::new(Self {
            image: Arc::new(RenderImage::new([Frame::new(pixels)])),
            sequence: frame.sequence,
            delay: frame.delay,
            _pixels: frame.lease,
        }))
    }
}

struct Placement {
    activity: EffectActivity,
    stream: Option<StreamImageHandle>,
    atlas_bytes: Option<StreamImageLease>,
    painted: Option<u64>,
    blocked: bool,
    _subscriptions: Vec<Subscription>,
}

impl Placement {
    fn active(&self) -> bool {
        self.activity.focused() && !self.activity.hidden()
    }
}

pub(super) struct Playback {
    path: PathBuf,
    kind: pebrel_settings::BackgroundMediaKind,
    front: Option<Arc<Front>>,
    pending: Option<Arc<Front>>,
    cursor: Option<video::Cursor>,
    cancellation: Arc<AtomicBool>,
    producing: bool,
    timer: Option<Task<()>>,
    media_time: Duration,
    active_since: Option<Instant>,
    next_at: Duration,
    generation: u64,
    failed: bool,
    presentable: bool,
    frozen: bool,
    enabled: bool,
    ended: bool,
    placements: HashMap<WindowId, Placement>,
    cpu: StreamImageBudgets,
    jobs: StreamImageBudgets,
    gpu: StreamImageBudgets,
    ui_thread: std::thread::ThreadId,
    _closed: Subscription,
}

impl Playback {
    pub fn new(
        path: PathBuf,
        kind: pebrel_settings::BackgroundMediaKind,
        cx: &mut Context<Self>,
    ) -> Self {
        let weak = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, id| {
            let _ = weak.update(cx, |this, cx| {
                this.placements.remove(&id);
                this.reconcile(cx);
                if this.placements.is_empty() {
                    this.cancel(cx);
                }
            });
        });
        cx.on_release(|this, cx| this.cancel(cx)).detach();
        let gpu_global = gpu_budget(cx);
        let cpu_global = cx.global::<GlobalBudgets>().cpu.clone();
        let decoder_global = cx.global::<GlobalBudgets>().decoder.clone();
        Self {
            path,
            kind,
            front: None,
            pending: None,
            cursor: None,
            cancellation: Arc::default(),
            producing: false,
            timer: None,
            media_time: Duration::ZERO,
            active_since: None,
            next_at: Duration::ZERO,
            generation: 0,
            failed: false,
            presentable: false,
            frozen: false,
            enabled: true,
            ended: false,
            placements: HashMap::new(),
            cpu: StreamImageBudgets::new(
                StreamImageBudget::with_allocation_limit(32 * 1024 * 1024, 8),
                cpu_global.clone(),
            ),
            jobs: StreamImageBudgets::new(
                StreamImageBudget::with_allocation_limit(1, 1),
                decoder_global,
            ),
            gpu: StreamImageBudgets::new(StreamImageBudget::new(16 * 1024 * 1024), gpu_global),
            ui_thread: std::thread::current().id(),
            _closed: closed,
        }
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        self.reconcile(cx);
    }

    pub fn has_front(&self) -> bool {
        self.presentable && self.front.is_some()
    }

    pub fn failed(&self) -> bool {
        self.failed
    }

    pub fn touch(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Arc<Front>, Option<StreamImageHandle>)> {
        if self.failed && self.front.is_none() {
            return None;
        }
        let id = window.window_handle().window_id();
        let activity = EffectActivity::capture(window);
        if let Some(placement) = self.placements.get_mut(&id) {
            placement.activity = activity;
        } else {
            let observe = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                if let Some(placement) =
                    this.placements.get_mut(&window.window_handle().window_id())
                {
                    placement.activity = EffectActivity::capture(window);
                }
                this.reconcile(cx);
            };
            let activation = cx.observe_window_activation(window, observe);
            let bounds = cx.observe_window_bounds(window, observe);
            self.placements.insert(
                id,
                Placement {
                    activity,
                    stream: video::STREAM_TEXTURES
                        .then(|| window.create_stream_image(self.gpu.clone(), cx)),
                    atlas_bytes: None,
                    painted: None,
                    blocked: false,
                    _subscriptions: vec![activation, bounds],
                },
            );
        }
        self.reconcile(cx);
        let front = self.front.clone()?;
        let placement = self.placements.get_mut(&id)?;
        if placement.stream.is_none() && placement.atlas_bytes.is_none() {
            let bytes = front.image.as_bytes(0)?.len() as u64;
            match self.gpu.reserve(bytes) {
                Ok(lease) => placement.atlas_bytes = Some(lease),
                Err(error) => {
                    log::warn!("wallpaper image atlas budget: {error:#}");
                    self.fail(cx);
                    return None;
                },
            }
        }
        Some((front, placement.stream.clone()))
    }

    fn permitted(&self, cx: &App) -> bool {
        self.enabled
            && !self.ended
            && !self.failed
            && !self.frozen
            && !cx.reduce_motion()
            && self.placements.values().any(Placement::active)
    }

    fn capacity(&self) -> bool {
        self.placements.values().any(|p| {
            p.active()
                && !p.blocked
                && (p.stream.is_some()
                    || self.front.as_ref().is_none_or(|front| p.painted == Some(front.sequence)))
        })
    }

    fn elapsed(&self) -> Duration {
        self.media_time + self.active_since.map_or(Duration::ZERO, |s| s.elapsed())
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        // Closing the last placement cancels the owning worker. Reopening waits
        // for its pending result to be refused before starting a fresh source.
        if !self.producing
            && !self.ended
            && !self.frozen
            && !self.failed
            && !self.placements.is_empty()
            && self.cancellation.load(Ordering::Acquire)
        {
            self.cancellation = Arc::default();
        }
        let permitted = self.permitted(cx);
        if permitted && self.active_since.is_none() {
            self.active_since = Some(Instant::now());
        }
        if !permitted && self.active_since.is_some() {
            self.media_time += self.active_since.take().unwrap().elapsed();
            self.generation = self.generation.wrapping_add(1);
            self.timer.take();
        }
        if self.failed || self.frozen || self.ended || !self.enabled || self.placements.is_empty() {
            return;
        }
        if self.front.is_none() && !self.producing {
            if let Some(front) = self.pending.take() {
                self.publish(front, cx);
            } else {
                self.prepare(cx);
            }
        } else if permitted {
            if self.pending.is_none() && !self.producing && self.capacity() {
                self.prepare(cx);
            }
            self.arm(cx);
        }
    }

    fn arm(&mut self, cx: &mut Context<Self>) {
        if !self.permitted(cx)
            || !self.capacity()
            || self.timer.is_some()
            || self.producing
            || self.pending.is_none()
        {
            return;
        }
        let wait = self.next_at.saturating_sub(self.elapsed());
        let generation = self.generation;
        self.timer = Some(cx.spawn(async move |entity, cx| {
            cx.background_executor().timer(wait).await;
            let _ = entity.update(cx, |this, cx| {
                this.timer.take();
                if generation != this.generation {
                    return;
                }
                if !this.permitted(cx) {
                    this.reconcile(cx);
                    return;
                }
                if let Some(front) = this.pending.take() {
                    this.publish(front, cx);
                }
            });
        }));
    }

    fn prepare(&mut self, cx: &mut Context<Self>) {
        if self.producing || self.failed || self.frozen || self.cancellation.load(Ordering::Acquire)
        {
            return;
        }
        self.producing = true;
        let mut cursor = self.cursor.take();
        let path = self.path.clone();
        let kind = self.kind;
        let cpu = self.cpu.clone();
        let jobs = self.jobs.clone();
        let ui_thread = self.ui_thread;
        let cancellation = self.cancellation.clone();
        let receipt_cancellation = cancellation.clone();
        let decoder = cx.global::<GlobalBudgets>().decoder.clone();
        let executor = cx.background_executor().clone();
        let task = cx.background_executor().spawn(async move {
            // A replacement must not overlap native teardown of the old source.
            // Admission belongs to the native worker until its actual exit.
            let deadline = Instant::now() + Duration::from_secs(5);
            while cursor.is_none()
                && decoder.preparations() != 0
                && !cancellation.load(Ordering::Acquire)
                && Instant::now() < deadline
            {
                executor.timer(Duration::from_millis(10)).await;
            }
            let result = (|| {
                anyhow::ensure!(!cancellation.load(Ordering::Acquire), "video request cancelled");
                if cursor.is_none() {
                    cursor = Some(match kind {
                        pebrel_settings::BackgroundMediaKind::Video => {
                            video::Cursor::start(path, cpu, jobs, ui_thread, cancellation.clone())?
                        },
                        #[cfg(feature = "gif-background")]
                        pebrel_settings::BackgroundMediaKind::Gif => video::Cursor::start_gif(
                            path,
                            cpu,
                            jobs,
                            ui_thread,
                            cancellation.clone(),
                        )?,
                        _ => anyhow::bail!("animated background kind is unavailable"),
                    });
                }
                cursor.as_mut().unwrap().next_frame()?.map(Front::new).transpose()
            })();
            (cursor, result)
        });
        cx.spawn(async move |entity, cx| {
            let (cursor, result) = task.await;
            let _ = entity.update(cx, |this, cx| {
                this.producing = false;
                if receipt_cancellation.load(Ordering::Acquire) {
                    drop(cursor);
                    this.reconcile(cx);
                    return;
                }
                this.cursor = cursor;
                match result {
                    Ok(Some(front)) => {
                        this.pending = Some(front);
                        this.reconcile(cx);
                    },
                    Ok(None) => {
                        // 有限循环 GIF 停在末帧，不把正常结束当错误，也不重新启动解码器。
                        this.ended = true;
                        this.cursor.take();
                        this.reconcile(cx);
                    },
                    Err(error) => {
                        log::warn!("video background decode failed: {error:#}");
                        this.failed = true;
                        this.timer.take();
                        this.cursor.take();
                        if error.is::<video::MissingVideoCodec>() {
                            crate::gpui_shell::wallpaper::show_wallpaper_warning(
                                crate::i18n::Message::WallpaperVideoCodec,
                                cx,
                            );
                        } else if let Some(reason) =
                            error.downcast_ref::<video::VideoAdmissionError>()
                        {
                            use crate::i18n::Message;
                            let message = match reason {
                                video::VideoAdmissionError::FileSize => {
                                    Message::WallpaperVideoFileSize
                                },
                                video::VideoAdmissionError::Resolution => {
                                    Message::WallpaperVideoResolution
                                },
                                video::VideoAdmissionError::Format => Message::WallpaperVideoFormat,
                                video::VideoAdmissionError::FrameRate => {
                                    Message::WallpaperVideoFrameRate
                                },
                            };
                            crate::gpui_shell::wallpaper::show_wallpaper_warning(message, cx);
                        } else {
                            super::show_media_error(this.kind, cx);
                        }
                    },
                }
            });
        })
        .detach();
    }

    fn publish(&mut self, front: Arc<Front>, cx: &mut Context<Self>) {
        let first = self.front.is_none();
        self.next_at = if first {
            self.elapsed() + front.delay
        } else {
            (self.next_at + front.delay).max(self.elapsed())
        };
        if let Some(previous) = self.front.replace(front)
            && !video::STREAM_TEXTURES
        {
            // Later publications run from the clock, between window updates.
            cx.drop_image(previous.image.clone(), None);
        }
        self.refresh_placements(cx);
        if self.permitted(cx) && self.capacity() {
            self.prepare(cx);
        }
    }

    pub fn mark_presentable(&mut self, id: WindowId, sequence: u64, cx: &mut Context<Self>) {
        if let Some(placement) = self.placements.get_mut(&id) {
            placement.painted = Some(sequence);
        }
        if !self.presentable {
            self.presentable = true;
            if !self.frozen && cx.has_global::<super::VisualEffects>() {
                cx.global_mut::<super::VisualEffects>().scene_media.previous.take();
            }
            cx.defer(super::refresh_surface_opacity);
            self.refresh_placements(cx);
        }
        self.reconcile(cx);
    }

    pub fn wait_for_gpu(
        &mut self,
        id: WindowId,
        completion: StreamImageCompletion,
        cx: &mut Context<Self>,
    ) {
        let Some(placement) = self.placements.get_mut(&id) else {
            return;
        };
        if placement.blocked {
            return;
        }
        placement.blocked = true;
        if !self.capacity() {
            self.timer.take();
        }
        let task = cx.background_executor().spawn(async move { completion.wait() });
        cx.spawn(async move |entity, cx| {
            let result = task.await;
            let _ = entity.update(cx, |this, cx| {
                let Some(p) = this.placements.get_mut(&id) else { return };
                p.blocked = false;
                if let Err(error) = result {
                    log::warn!("video background completion failed: {error:#}");
                    this.failed = true;
                    this.cancel(cx);
                    super::show_media_error(this.kind, cx);
                } else {
                    this.reconcile(cx);
                }
            });
        })
        .detach();
    }

    pub fn freeze(&mut self) {
        self.frozen = true;
        self.cancellation.store(true, Ordering::Release);
        self.timer.take();
        self.pending.take();
        if let Some(mut cursor) = self.cursor.take() {
            cursor.close();
        }
    }

    pub fn fail(&mut self, cx: &mut Context<Self>) {
        if !self.failed {
            self.failed = true;
            self.cancel(cx);
            super::show_media_error(self.kind, cx);
            cx.defer(super::refresh_surface_opacity);
        }
    }

    fn cancel(&mut self, cx: &mut App) {
        self.cancellation.store(true, Ordering::Release);
        self.generation = self.generation.wrapping_add(1);
        self.active_since = None;
        self.media_time = Duration::ZERO;
        self.next_at = Duration::ZERO;
        self.timer.take();
        self.pending.take();
        let front = self.front.take();
        let placements = std::mem::take(&mut self.placements);
        if !video::STREAM_TEXTURES
            && let Some(front) = front
        {
            // Release after a settings callback has returned its active window to App.
            cx.defer(move |cx| {
                cx.drop_image(front.image.clone(), None);
                drop(placements);
                cx.refresh_windows();
            });
        }
        self.presentable = false;
        self.ended = false;
        if let Some(mut cursor) = self.cursor.take() {
            cursor.close();
        }
    }

    fn refresh_placements(&self, cx: &mut Context<Self>) {
        let ids: Vec<_> = self.placements.keys().copied().collect();
        cx.defer(move |cx| {
            for window in
                cx.windows().into_iter().filter(|window| ids.contains(&window.window_id()))
            {
                let _ = window.update(cx, |_, window, _| window.refresh());
            }
        });
    }
}

#[cfg(all(test, feature = "gpui-test-support", not(windows)))]
#[gpui::test]
fn replacing_or_closing_an_atlas_frame_retires_every_window(cx: &mut gpui::TestAppContext) {
    use gpui::{IntoElement, ParentElement, Render, Styled, div, img, px};

    struct Picture(Option<Arc<RenderImage>>);
    impl Render for Picture {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().children(self.0.clone().map(|image| img(image).size(px(16.0))))
        }
    }

    let local = StreamImageBudget::new(8);
    let budgets = StreamImageBudgets::new(local.clone(), StreamImageBudget::new(8));
    let frame = |sequence| {
        Front::new(video::Frame {
            width: 1,
            height: 1,
            pixels: vec![1, 2, 3, 255],
            delay: Duration::from_secs(1),
            pts_100ns: 0,
            sequence,
            loops: 0,
            lease: budgets.reserve(4).unwrap(),
        })
        .unwrap()
    };
    let first = frame(1);
    let original = first.image.clone();
    let actor =
        cx.new(|cx| Playback::new(PathBuf::new(), pebrel_settings::BackgroundMediaKind::Gif, cx));
    actor.update(cx, |actor, cx| actor.publish(first, cx));
    let windows = [(); 2].map(|()| {
        let handle = cx.add_window(|_, _| Picture(Some(original.clone())));
        (gpui::AnyWindowHandle::from(handle), handle.root(cx).unwrap())
    });
    for (handle, _) in &windows {
        handle
            .update(cx, |_, window, cx| {
                let _ = window.draw(cx);
                assert!(window.has_image_atlas_entry(&original));
            })
            .unwrap();
    }

    let second = frame(2);
    let replacement = second.image.clone();
    assert_eq!(local.used(), 8);
    actor.update(cx, |actor, cx| actor.publish(second, cx));
    assert_eq!(local.used(), 4);
    for (handle, picture) in &windows {
        handle
            .update(cx, |_, window, cx| {
                assert!(!window.has_image_atlas_entry(&original));
                picture.update(cx, |picture, cx| {
                    picture.0 = Some(replacement.clone());
                    cx.notify();
                });
                let _ = window.draw(cx);
                assert!(window.has_image_atlas_entry(&replacement));
                picture.update(cx, |picture, cx| {
                    picture.0 = None;
                    cx.notify();
                });
            })
            .unwrap();
    }
    // GPUI runs entity release callbacks at the end of an app update.
    cx.update(|_| drop(actor));
    assert_eq!(local.used(), 0);
    for (handle, _) in windows {
        handle
            .update(cx, |_, window, _| assert!(!window.has_image_atlas_entry(&replacement)))
            .unwrap();
    }
}
