use super::*;

fn advance_without_paint(cx: &mut VisualTestContext, elapsed: Duration) -> usize {
    cx.executor().advance_clock(elapsed);
    cx.run_until_parked();
    cx.update(|window, cx| window.simulate_next_frame(cx))
}

#[gpui::test]
fn visible_spinner_waits_before_requesting_another_screen_frame(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner.phase);

    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(12)), 0);
    assert_eq!(workspace.read_with(&window, |workspace, _| workspace.spinner.phase), phase);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(5)), 1);
    assert_ne!(workspace.read_with(&window, |workspace, _| workspace.spinner.phase), phase);
}

#[gpui::test]
fn many_badges_and_unrelated_redraws_share_one_spinner_deadline(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1; 4], cx);
    assert_spinner_running(&workspace, &mut window);

    for _ in 0..3 {
        workspace.update(&mut window, |_, cx| cx.notify());
        draw(&mut window);
        assert_eq!(advance_without_paint(&mut window, Duration::from_millis(4)), 0);
    }
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(5)), 1);
    draw(&mut window);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(10)), 0);
}

#[gpui::test]
fn hiding_window_during_spinner_delay_leaves_no_frame_demand(cx: &mut TestAppContext) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner.phase);
    workspace.update(&mut window, |workspace, _| workspace.window_hidden = true);

    assert_eq!(advance_without_paint(&mut window, Duration::from_secs(1)), 0);
    workspace.read_with(&window, |workspace, _| {
        assert_eq!(workspace.spinner.phase, phase);
        assert!(workspace.spinner.frame_task.is_none());
    });
    workspace.update(&mut window, |workspace, cx| {
        workspace.window_hidden = false;
        cx.notify();
    });
    draw(&mut window);
    assert_spinner_running(&workspace, &mut window);
}

#[gpui::test]
fn delayed_spinner_frame_uses_elapsed_time_without_replaying_missed_frames(
    cx: &mut TestAppContext,
) {
    let (workspace, _terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let phase = workspace.read_with(&window, |workspace, _| workspace.spinner.phase);

    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(500)), 1);
    workspace.read_with(&window, |workspace, _| {
        assert!((workspace.spinner.phase - (phase + 0.5).rem_euclid(1.0)).abs() < 0.0001);
    });
    draw(&mut window);
    assert_eq!(advance_without_paint(&mut window, Duration::from_millis(10)), 0);
}

#[gpui::test]
fn sixty_spinner_frames_reuse_workspace_content(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[2, 1, 1], cx);
    assert_spinner_running(&workspace, &mut window);
    let before = workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders);
    let frames_before =
        workspace.read_with(&window, |workspace, _| workspace.spinner.painted_frames.get());
    let snapshots: Vec<_> =
        terminals.iter().take(2).map(|view| painted(view, &mut window).count).collect();
    for _ in 0..60 {
        assert_eq!(spinner_tick(&mut window), 1);
        workspace.read_with(&window, |workspace, _| {
            assert_eq!(workspace.spinner.painted_phase.get(), Some(workspace.spinner.phase));
        });
    }
    assert_eq!(
        workspace.read_with(&window, |workspace, _| workspace.spinner.painted_frames.get()),
        frames_before + 60
    );
    assert_eq!(
        workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders),
        before,
        "spinner motion must not rebuild workspace chrome or content"
    );
    for (terminal, count) in terminals.iter().zip(snapshots) {
        assert_eq!(painted(terminal, &mut window).count, count);
    }

    workspace.update(&mut window, |workspace, cx| {
        workspace.sidebar_collapsed = true;
        cx.notify();
    });
    draw(&mut window);
    assert_spinner_stopped(&workspace, &mut window);
    assert!(
        workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders) > before
    );
}

#[gpui::test]
fn terminal_output_invalidates_content_between_spinner_frames(cx: &mut TestAppContext) {
    let (workspace, terminals, _receivers, mut window) = open_painted_workspace(&[1], cx);
    assert_spinner_running(&workspace, &mut window);
    let before = workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders);
    terminals[0].update(&mut window, |view, cx| {
        feed(view, b"\r\noutput-during-spinner");
        cx.notify();
    });
    draw(&mut window);
    assert!(painted(&terminals[0], &mut window).text.contains("output-during-spinner"));
    let after = workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders);
    assert!(after > before);
    assert_spinner_running(&workspace, &mut window);
    assert_eq!(
        workspace.read_with(&window, |workspace, _| workspace.spinner.content_renders),
        after
    );
}
