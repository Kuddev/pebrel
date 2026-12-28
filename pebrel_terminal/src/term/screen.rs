//! Screen switches and uncommitted primary grid resizes.

use std::mem;

use super::{Term, TermMode};
use crate::event::WindowSize;
use crate::vte::ansi::{KeyboardModes, KeyboardModesApplyBehavior};

impl<T> Term<T> {
    /// Apply the selected grid size and retain the child geometry during a preview.
    pub fn resize_with_pty(&mut self, size: WindowSize, pty_size: WindowSize) {
        self.resize(size);
        if size.num_cols != pty_size.num_cols || size.num_lines != pty_size.num_lines {
            self.preview_pty_size = Some(pty_size);
        }
    }

    /// Swap primary and alternate screen buffer.
    pub fn swap_alt(&mut self) {
        self.invalidate_mouse_input();
        self.reset_input_cluster();
        self.reading.invalidate();
        self.cancel_redraw_anchor();
        if !self.mode.contains(TermMode::ALT_SCREEN) {
            // The first repaint may share a read with the screen switch. Restore
            // PTY coordinates before copying the cursor or parsing that repaint.
            if let Some(size) = self.preview_pty_size.take() {
                self.resize(size);
            }

            // Set alt screen cursor to the current primary screen cursor.
            self.inactive_grid.copy_cursor_from(&self.grid);

            self.save_cursor_state();

            // Reset alternate screen contents.
            self.inactive_grid.reset_region(..);
        }

        mem::swap(&mut self.keyboard_mode_stack, &mut self.inactive_keyboard_mode_stack);
        let keyboard_mode =
            self.keyboard_mode_stack.last().copied().unwrap_or(KeyboardModes::NO_MODE).into();
        self.set_keyboard_mode(keyboard_mode, KeyboardModesApplyBehavior::Replace);

        mem::swap(&mut self.grid, &mut self.inactive_grid);
        self.mode ^= TermMode::ALT_SCREEN;
        if !self.mode.contains(TermMode::ALT_SCREEN) {
            self.restore_cursor_origin();
        }
        self.selection = None;
        self.mark_fully_damaged();
    }
}
