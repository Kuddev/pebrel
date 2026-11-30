//! Native procedural wallpaper keeps compile work and GPU waits off the UI thread.
use crate::gpui_shell::wallpaper::{WallpaperLayout, refresh_surface_opacity, show_shader_error};
use crate::platform::{shader_underlay, video_underlay::Layout};
use gpui::{
    App, AppContext, Bounds, Context, Pixels, StreamImageBudget, StreamImageBudgets, Subscription,
    Task, Window, WindowId, point, px,
};
use pebrel_settings::BackgroundEffects;
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

#[path = "../shader/msl.rs"]
mod compile;

struct Placement {
    target: shader_underlay::Target,
    ready: bool,
    _subscriptions: Vec<Subscription>,
}
struct Program {
    native: Arc<shader_underlay::Program>,
    animated: bool,
    periodic: bool,
}

pub(super) struct Procedural {
    settings: BackgroundEffects,
    program: Option<Program>,
    placements: HashMap<WindowId, Placement>,
    jobs: StreamImageBudgets,
    gpu: StreamImageBudgets,
    compiling: bool,
    rendering: bool,
    failed: bool,
    enabled: bool,
    cancelled: Arc<AtomicBool>,
    timer: Option<Task<()>>,
    media_time: Duration,
    active_since: Option<Instant>,
    _closed: Subscription,
}

impl Procedural {
    pub(super) fn new(settings: BackgroundEffects, cx: &mut Context<Self>) -> Self {
        let weak = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, id| {
            let _ = weak.update(cx, |this, cx| {
                this.placements.remove(&id);
                this.reconcile(cx);
            });
        });
        cx.on_release(|this, _| {
            this.cancelled.store(true, Ordering::Release);
        })
        .detach();
        Self {
            settings,
            program: None,
            placements: HashMap::new(),
            jobs: crate::gpui_shell::wallpaper::budgets::compiler_budget(cx),
            gpu: StreamImageBudgets::new(
                StreamImageBudget::new(16 * 1024 * 1024),
                crate::gpui_shell::wallpaper::budgets::gpu_budget(cx),
            ),
            compiling: false,
            rendering: false,
            failed: false,
            enabled: true,
            cancelled: Arc::default(),
            timer: None,
            media_time: Duration::ZERO,
            active_since: None,
            _closed: closed,
        }
    }

    pub(super) fn has_front(&self) -> bool {
        !self.failed && self.enabled && self.placements.values().any(|placement| placement.ready)
    }

    pub(super) fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.enabled = enabled;
        for p in self.placements.values() {
            p.target.set_enabled(enabled && p.ready);
        }
        self.reconcile(cx);
    }

    fn compile(&mut self, cx: &mut Context<Self>) {
        if self.compiling || self.program.is_some() || self.failed || !self.enabled {
            return;
        }
        self.compiling = true;
        let settings = self.settings.clone();
        let cancelled = self.cancelled.clone();
        let jobs = self.jobs.clone();
        let executor = cx.background_executor().clone();
        let worker = executor.clone().spawn(async move {
            let deadline = Instant::now() + Duration::from_secs(5);
            loop {
                if cancelled.load(Ordering::Acquire) {
                    return Ok(None);
                }
                match jobs.reserve_preparation() {
                    Ok(_permit) => {
                        let Some(program) = compile::compile(&settings)? else { return Ok(None) };
                        if cancelled.load(Ordering::Acquire) {
                            return Ok(None);
                        }
                        let native =
                            shader_underlay::Program::compile(&program.source, &program.entry)?;
                        return Ok(Some(Program {
                            native: Arc::new(native),
                            animated: program.animated,
                            periodic: program.periodic,
                        }));
                    },
                    Err(error) if Instant::now() >= deadline => return Err(error),
                    Err(_) => executor.timer(Duration::from_millis(10)).await,
                }
            }
        });
        cx.spawn(async move |entity, cx| {
            let result = worker.await;
            let _ = entity.update(cx, |this, cx| {
                this.compiling = false;
                match result {
                    Ok(program) => this.program = program,
                    Err(error) => this.fail(&error, cx),
                }
                cx.refresh_windows();
            });
        })
        .detach();
    }

    pub(super) fn paint(
        &mut self,
        bounds: Bounds<Pixels>,
        under_chrome: bool,
        layout: WallpaperLayout,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.failed || !self.enabled {
            return false;
        }
        self.compile(cx);
        let Some(program) = self.program.as_ref() else { return false };
        let id = window.window_handle().window_id();
        if !self.placements.contains_key(&id) {
            let target =
                match shader_underlay::Target::new(program.native.clone(), &self.gpu, window) {
                    Ok(target) => target,
                    Err(error) => {
                        self.fail(&error, cx);
                        return false;
                    },
                };
            target.set_enabled(false);
            let activation = cx.observe_window_activation(window, |this, _, cx| this.reconcile(cx));
            let bounds_changed = cx.observe_window_bounds(window, |this, _, cx| this.reconcile(cx));
            self.placements.insert(
                id,
                Placement {
                    target,
                    ready: false,
                    _subscriptions: vec![activation, bounds_changed],
                },
            );
        }
        let anchor = if layout.cover_chrome {
            Bounds::new(point(px(0.0), px(0.0)), window.viewport_size())
        } else {
            bounds
        };
        let radius = if under_chrome { px(0.0) } else { crate::gpui_shell::theme::card_radius(cx) };
        let opacity = crate::gpui_shell::wallpaper::underlay_layer_opacity(cx);
        self.placements[&id].target.arrange(
            &Layout {
                bounds,
                anchor,
                radius,
                opacity,
                fit: layout.fit,
                alignment: layout.alignment,
            },
            window,
        );
        self.reconcile(cx);
        self.placements.get(&id).is_some_and(|placement| placement.ready)
    }

    fn elapsed(&self) -> Duration {
        self.media_time + self.active_since.map_or(Duration::ZERO, |start| start.elapsed())
    }

    fn moving(&self, cx: &App) -> bool {
        self.enabled
            && !self.failed
            && !cx.reduce_motion()
            && self.settings.timing.speed > 0.0
            && self.program.as_ref().is_some_and(|program| program.animated)
            && self.placements.values().any(|placement| placement.target.active())
    }

    fn reconcile(&mut self, cx: &mut Context<Self>) {
        let moving = self.moving(cx);
        if moving {
            self.active_since.get_or_insert_with(Instant::now);
        } else if let Some(start) = self.active_since.take() {
            self.media_time += start.elapsed();
        }
        let pending = self.placements.values().any(|placement| !placement.ready);
        if !self.enabled || self.failed || (!moving && !pending) {
            self.timer.take();
            return;
        }
        if self.timer.is_some() || self.rendering || self.program.is_none() {
            return;
        }
        let delay = if pending { Duration::ZERO } else { self.settings.timing.interval() };
        self.timer = Some(cx.spawn(async move |entity, cx| {
            cx.background_executor().timer(delay).await;
            let _ = entity.update(cx, |this, cx| {
                this.timer.take();
                this.render(cx);
            });
        }));
    }

    fn render(&mut self, cx: &mut Context<Self>) {
        if self.failed || !self.enabled || self.rendering {
            return;
        }
        let moving = self.moving(cx);
        let Some((&id, placement)) = self
            .placements
            .iter()
            .find(|(_, p)| !p.ready)
            .or_else(|| self.placements.iter().find(|(_, p)| moving && p.target.active()))
        else {
            return;
        };
        let Some(program) = self.program.as_ref() else { return };
        let seconds = self.elapsed().as_secs_f64() * f64::from(self.settings.timing.speed);
        let time = if program.periodic { (seconds % 6.0) as f32 } else { seconds as f32 };
        let values = [960.0, 540.0, time, self.settings.parameter];
        let frame = placement.target.frame();
        let cancelled = self.cancelled.clone();
        self.rendering = true;
        let worker = cx.background_executor().spawn(async move {
            if cancelled.load(Ordering::Acquire) {
                return Ok(false);
            }
            frame.render(values).await.map(|()| true)
        });
        cx.spawn(async move |entity, cx| {
            let result = worker.await;
            let _ = entity.update(cx, |this, cx| {
                this.rendering = false;
                match result {
                    Ok(true) => {
                        if let Some(p) = this.placements.get_mut(&id) {
                            let first = !p.ready;
                            p.ready = true;
                            p.target.set_enabled(this.enabled);
                            if first {
                                cx.defer(|cx| {
                                    super::tick(cx);
                                    refresh_surface_opacity(cx);
                                    cx.refresh_windows();
                                });
                            }
                        }
                    },
                    Ok(false) => {},
                    Err(error) => this.fail(&error, cx),
                }
                this.reconcile(cx);
            });
        })
        .detach();
    }

    fn fail(&mut self, error: &dyn std::fmt::Display, cx: &mut Context<Self>) {
        log::warn!("native wallpaper shader failed: {error}");
        self.failed = true;
        self.timer.take();
        self.placements.clear();
        self.program.take();
        cx.defer(|cx| {
            show_shader_error(cx);
            super::tick(cx);
            refresh_surface_opacity(cx);
            cx.refresh_windows();
        });
    }
}
