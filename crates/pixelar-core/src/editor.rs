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

    fn normalize_region(&self, region: Option<(u32, u32, u32, u32)>) -> (u32, u32, u32, u32) {
        let (w, h) = self.image.dimensions();
        region
            .map(|(a, b, c, d)| (a.min(c).min(w), b.min(d).min(h), a.max(c).min(w), b.max(d).min(h)))
            .unwrap_or((0, 0, w, h))
    }

    pub fn shift_region(
        &mut self,
        region: Option<(u32, u32, u32, u32)>,
        dx: i32,
        dy: i32,
    ) -> usize {
        if dx == 0 && dy == 0 {
            return 0;
        }
        let (w, h) = self.image.dimensions();
        let (x0, y0, x1, y1) = self.normalize_region(region);
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }

        self.push_undo();
        let snap = self.image.clone();

        for y in y0..y1 {
            for x in x0..x1 {
                if snap.get_pixel(x, y)[3] > 0 {
                    self.image.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                }
            }
        }

        let mut moved = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let px = *snap.get_pixel(x, y);
                if px[3] > 0 {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx >= 0 && nx < w as i32 && ny >= 0 && ny < h as i32 {
                        self.image.put_pixel(nx as u32, ny as u32, px);
                        moved += 1;
                    }
                }
            }
        }
        moved
    }

    pub fn flip_horizontal(&mut self, region: Option<(u32, u32, u32, u32)>) -> usize {
        let (x0, y0, x1, y1) = self.normalize_region(region);
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }

        self.push_undo();
        let snap = self.image.clone();
        let mut flipped = 0usize;
        for y in y0..y1 {
            for x in x0..x1 {
                let src_x = x0 + (x1 - 1 - x);
                let px = *snap.get_pixel(src_x, y);
                self.image.put_pixel(x, y, px);
                if px[3] > 0 {
                    flipped += 1;
                }
            }
        }
        flipped
    }

    pub fn recolor(
        &mut self,
        region: Option<(u32, u32, u32, u32)>,
        from_rgb: [u8; 3],
        to_rgb: [u8; 3],
        tolerance: u32,
    ) -> usize {
        let (x0, y0, x1, y1) = self.normalize_region(region);
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }

        let tol_sq = (tolerance as i32) * (tolerance as i32);
        let mut changed = 0usize;
        let mut pushed = false;

        for y in y0..y1 {
            for x in x0..x1 {
                let px = self.image.get_pixel(x, y).0;
                if px[3] == 0 {
                    continue;
                }
                let dr = px[0] as i32 - from_rgb[0] as i32;
                let dg = px[1] as i32 - from_rgb[1] as i32;
                let db = px[2] as i32 - from_rgb[2] as i32;
                if dr * dr + dg * dg + db * db <= tol_sq {
                    if !pushed {
                        self.push_undo();
                        pushed = true;
                    }
                    self.image
                        .put_pixel(x, y, Rgba([to_rgb[0], to_rgb[1], to_rgb[2], px[3]]));
                    changed += 1;
                }
            }
        }
        changed
    }

    pub fn erase_region(&mut self, region: Option<(u32, u32, u32, u32)>) -> usize {
        let (x0, y0, x1, y1) = self.normalize_region(region);
        if x1 <= x0 || y1 <= y0 {
            return 0;
        }

        let mut erased = 0usize;
        let mut pushed = false;
        for y in y0..y1 {
            for x in x0..x1 {
                if self.image.get_pixel(x, y)[3] > 0 {
                    if !pushed {
                        self.push_undo();
                        pushed = true;
                    }
                    self.image.put_pixel(x, y, Rgba([0, 0, 0, 0]));
                    erased += 1;
                }
            }
        }
        erased
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_flip_recolor_and_erase_work_with_undo() {
        let mut img = RgbaImage::from_pixel(8, 8, Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 2, Rgba([200, 10, 10, 255]));
        let mut ed = PixelEditorState::new(img);

        assert_eq!(ed.shift_region(None, 2, 1), 1);
        assert_eq!(ed.image.get_pixel(3, 3).0, [200, 10, 10, 255]);
        assert_eq!(ed.image.get_pixel(1, 2).0[3], 0);

        assert_eq!(ed.recolor(None, [200, 10, 10], [10, 200, 10], 5), 1);
        assert_eq!(ed.image.get_pixel(3, 3).0, [10, 200, 10, 255]);

        assert_eq!(ed.flip_horizontal(None), 1);
        assert_eq!(ed.image.get_pixel(4, 3).0, [10, 200, 10, 255]);

        assert_eq!(ed.erase_region(Some((4, 3, 5, 4))), 1);
        assert_eq!(ed.image.get_pixel(4, 3).0[3], 0);

        assert!(ed.undo());
        assert_eq!(ed.image.get_pixel(4, 3).0, [10, 200, 10, 255]);
    }
}
