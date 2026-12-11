//! Motor puro de edición píxel a píxel y transformaciones geométricas con historial Undo/Redo.

use image::{Rgba, RgbaImage};
use std::collections::VecDeque;

pub struct PixelEditorState {
    pub image: RgbaImage,
    max_history: usize,
    undo_stack: Vec<RgbaImage>,
    redo_stack: Vec<RgbaImage>,
}

impl PixelEditorState {
    pub fn new(image: RgbaImage) -> Self {
        Self {
            image,
            max_history: 40,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn push_undo(&mut self) {
        self.undo_stack.push(self.image.clone());
        if self.undo_stack.len() > self.max_history {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.image.clone());
            self.image = prev;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.image.clone());
            self.image = next;
            true
        } else {
            false
        }
    }

    pub fn paint_pixel(&mut self, x: i32, y: i32, rgba: [u8; 4], brush_size: u32) -> bool {
        let size = brush_size.max(1) as i32;
        let half = size / 2;
        let (w, h) = (self.image.width() as i32, self.image.height() as i32);
        let mut changed = false;

        for dy in -half..(-half + size) {
            for dx in -half..(-half + size) {
                let px = x + dx;
                let py = y + dy;
                if px >= 0 && px < w && py >= 0 && py < h {
                    let cur = self.image.get_pixel(px as u32, py as u32).0;
                    if cur != rgba {
                        self.image.put_pixel(px as u32, py as u32, Rgba(rgba));
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    pub fn flood_fill(&mut self, x: u32, y: u32, rgba: [u8; 4]) -> bool {
        let (w, h) = self.image.dimensions();
        if x >= w || y >= h {
            return false;
        }
        let target = self.image.get_pixel(x, y).0;
        if target == rgba {
            return false;
        }

        self.push_undo();
        let mut visited = vec![false; (w * h) as usize];
        let mut queue = VecDeque::new();
        visited[(y * w + x) as usize] = true;
        queue.push_back((x, y));

        while let Some((cx, cy)) = queue.pop_front() {
            if self.image.get_pixel(cx, cy).0 != target {
                continue;
            }
            self.image.put_pixel(cx, cy, Rgba(rgba));
            for (nx, ny) in [
                (cx.checked_sub(1), Some(cy)),
                ((cx + 1 < w).then_some(cx + 1), Some(cy)),
                (Some(cx), cy.checked_sub(1)),
                (Some(cx), (cy + 1 < h).then_some(cy + 1)),
            ] {
                if let (Some(nx), Some(ny)) = (nx, ny) {
                    let idx = (ny * w + nx) as usize;
                    if !visited[idx] && self.image.get_pixel(nx, ny).0 == target {
                        visited[idx] = true;
                        queue.push_back((nx, ny));
                    }
                }
            }
        }
        true
    }

    pub fn wave_region(
        &mut self,
        region: Option<(u32, u32, u32, u32)>,
        amplitude: i32,
        phase: f64,
    ) -> usize {
        if amplitude == 0 {
            return 0;
        }
        let (w, h) = self.image.dimensions();
        let (x0, y0, x1, y1) = region
            .map(|(a, b, c, d)| (a.min(c).min(w), b.min(d).min(h), a.max(c).min(w), b.max(d).min(h)))
            .unwrap_or((0, 0, w, h));
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }

        self.push_undo();
        let snap = self.image.clone();
        let denom = ((y1 - y0).saturating_sub(1)).max(1) as f64;

        for y in y0..y1 {
            for x in x0..x1 {
                if snap.get_pixel(x, y)[3] > 0 {
                    self.image.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                }
            }
        }

        let mut moved = 0usize;
        for y in y0..y1 {
            let t = (y - y0) as f64 / denom;
            let dx = (amplitude as f64 * t * (2.0 * std::f64::consts::PI * 0.75 * t + phase).sin())
                .round() as i32;
            for x in x0..x1 {
                let px = *snap.get_pixel(x, y);
                if px[3] > 0 {
                    let nx = x as i32 + dx;
                    if nx >= 0 && nx < w as i32 {
                        self.image.put_pixel(nx as u32, y, px);
                        moved += 1;
                    }
                }
            }
        }
        moved
    }
}
