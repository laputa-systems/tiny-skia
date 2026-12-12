// Copyright 2006, 2016 The Android Open Source Project
// Copyright 2025 Google LLC
// Port of SkAnalyticEdge.cpp, SkScan_AAAPath.cpp and SkPathPriv.cpp under the BSD license in LICENSE.

use alloc::vec;
use alloc::vec::{IntoIter, Vec};
#[cfg(all(not(feature = "std"), feature = "no-std-float"))]
use tiny_skia_path::NoStdFloat;
use crate::{edge, path_geometry, Path, PathSegment, Point};

const ONE: i32 = 65536;
const QUARTER: i32 = ONE / 4;

fn mul(a: i32, b: i32) -> i32 {
    ((i64::from(a) * i64::from(b)) >> 16) as i32
}

fn divide(a: i32, b: i32) -> i32 {
    if (8..1024).contains(&b.abs()) && a.abs() < 4096 {
        (a * ((1 << 22) / b)) >> 6
    } else {
        crate::fixed_point::fdot16::div(a, b)
    }
}

fn snap(y: i32) -> i32 {
    (y + QUARTER / 2) & -QUARTER
}

struct Axis {
    pos: i32,
    delta: i32,
    step: i32,
    end: i32,
}

impl Axis {
    fn new(a: i32, b: i32, c: i32, shift: i32) -> Self {
        let half = (a - 2 * b + c) << 9;
        Self {
            pos: a << 8,
            delta: (((b - a) << 10) + (half >> shift)) >> 2,
            step: half >> (shift + 1),
            end: c << 8,
        }
    }

    fn advance(&mut self, shift: i32, last: bool) -> i32 {
        self.pos = if last { self.end } else { self.pos + (self.delta >> shift) };
        self.delta += self.step;
        self.pos
    }
}

struct Quad {
    x: Axis,
    y: Axis,
    shift: i32,
    remaining: i32,
    end_x: i32,
}

struct Edge {
    x: i32,
    top: i32,
    bottom: i32,
    dx: i32,
    dy: i32,
    winding: i32,
    quad: Option<Quad>,
}

impl Edge {
    fn new(p: Point, control: Option<Point>, q: Point) -> Option<Self> {
        let fixed = |n: f32| (n * 256.0) as i32;
        let (a, c, winding) = if p.y > q.y { (q, p, -1) } else { (p, q, 1) };
        let (x0, y0) = (fixed(a.x), fixed(a.y));
        let (x2, y2) = (fixed(c.x), fixed(c.y));
        let top = snap(y0 << 8);
        let bottom = snap(y2 << 8);
        if top == bottom {
            return None;
        }
        let mut edge = Edge {
            x: x0 << 8, top, bottom, winding, dx: 0, dy: 0, quad: None,
        };
        if let Some(b) = control {
            let (x1, y1) = (fixed(b.x), fixed(b.y));
            let dx = (2 * x1 - x0 - x2) >> 2;
            let dy = (2 * y1 - y0 - y2) >> 2;
            let shift = edge::diff_to_shift(dx, dy, 2).clamp(1, 6);
            let mut y = Axis::new(y0, y1, y2, shift);
            y.pos = top;
            y.end = bottom;
            edge.quad = Some(Quad {
                x: Axis::new(x0, x1, x2, shift), y, shift: shift - 1, remaining: 1 << shift, end_x: edge.x,
            });
            edge.bottom = top;
            if !edge.next_segment() {
                return None;
            }
        } else {
            let dx = (x2 - x0) >> 2;
            let dy = (bottom - top) >> 10;
            edge.dx = divide(dx, dy);
            edge.dy = inverse(dx, dy, edge.dx, edge.dx.abs());
        }
        Some(edge)
    }

    fn next_segment(&mut self) -> bool {
        let Some(q) = &mut self.quad else { return false };
        while q.remaining > 0 {
            q.remaining -= 1;
            let last = q.remaining == 0;
            let whole = !last && (q.y.delta >> q.shift).abs() >= 2 * ONE
                && i64::from(q.y.delta.abs()) * 64 > i64::from(q.x.delta.abs());
            let x = q.x.advance(q.shift, last);
            let y = q.y.advance(q.shift, last);
            let end = q.y.end.min(if whole { (y + ONE / 2) & -ONE } else { snap(y) });
            let dy = ((if whole { y } else { end }) - self.bottom) >> 10;
            if dy == 0 || end <= self.bottom {
                continue;
            }
            self.dx = divide((x - self.x) >> 10, dy);
            let end_x = if whole { x - mul(self.dx, y - end) } else { x };
            q.end_x = end_x;
            self.top = self.bottom;
            self.bottom = end;
            let dx = (end_x - self.x) >> 10;
            self.dy = inverse(dx, (end - self.top) >> 10, self.dx, (self.dx >> 10).abs());
            return true;
        }
        false
    }
}

fn inverse(dx: i32, dy: i32, dx_dy: i32, slope: i32) -> i32 {
    if dx == 0 || dx_dy == 0 {
        i32::MAX
    } else if slope == 0 {
        0
    } else if slope < 1024 {
        (1 << 22) / slope
    } else {
        divide(dy, dx).abs()
    }
}

fn edges(path: &Path) -> Option<Vec<Edge>> {
    let mut result = Vec::new();
    let mut start = Point::default();
    let mut from = start;
    let mut segments = path.segments();
    segments.set_auto_close(true);
    for segment in segments {
        match segment {
            PathSegment::MoveTo(p) => {
                start = p;
                from = p;
            }
            PathSegment::LineTo(p) => {
                result.extend(Edge::new(from, None, p));
                from = p;
            }
            PathSegment::QuadTo(b, p) => {
                let mut points = [Point::default(); 5];
                let splits = path_geometry::chop_quad_at_y_extrema(&[from, b, p], &mut points);
                for i in [0, 2].iter().copied().take(splits + 1) {
                    result.extend(Edge::new(points[i], Some(points[i + 1]), points[i + 2]));
                }
                from = p;
            }
            PathSegment::Close => from = start,
            PathSegment::CubicTo(..) => return None,
        }
    }
    result.sort_by_key(|e| (e.top, e.x, e.dx));
    Some(result)
}

fn triangle(a: i32, b: i32) -> u8 {
    (((a >> 11) * (a >> 11) * (b >> 11)) >> 8) as u8
}

fn partial(alpha: u8, full: u8) -> u8 {
    ((u16::from(alpha) * u16::from(full)) >> 8) as u8
}

fn ceil(x: i32) -> i32 {
    (x + ONE - 1) >> 16
}

struct Side {
    low: i32,
    high: i32,
    dy: i32,
}

impl Side {
    fn new(a: i32, b: i32, dy: i32) -> Self {
        Self { low: a.min(b), high: a.max(b), dy }
    }

    fn outside(&self, pixel: i32, left: bool, full: u8) -> u8 {
        let start = self.low >> 16;
        let stop = ceil(self.high);
        if pixel < start || pixel >= stop {
            return 0;
        }
        let first = (start + 1) * ONE - self.low;
        let last = self.high - (stop - 1) * ONE;
        if stop == start + 1 {
            let width = if left { ONE - first + last } else { ONE - last + first };
            return partial((width >> 9) as u8, full);
        }
        let (distance, near, far) = if left {
            (stop - 1 - pixel, last, first)
        } else {
            (pixel - start, first, last)
        };
        if distance == stop - start - 1 {
            full.wrapping_sub(triangle(far, self.dy))
        } else if stop == start + 2 {
            triangle(near, self.dy)
        } else {
            let height = mul(near, self.dy);
            if distance == 0 {
                (mul(near, height) >> 9) as u8
            } else {
                (height.saturating_add(self.dy >> 1)
                    .saturating_add(self.dy.saturating_mul(distance - 1)) >> 8) as u8
            }
        }
    }
}

struct Row<'a> {
    pixels: &'a mut [u8],
    buffered: &'a mut [u8],
    full: u8,
    small: bool,
}

impl Row<'_> {
    fn trapezoid(&mut self, ul: i32, ur: i32, mut ll: i32, mut lr: i32,
                 ldy: i32, rdy: i32, close: bool) {
        if ul > ur || (ul == ur && ll == lr) {
            return;
        }
        if ll > lr {
            ll = (ul.min(ll).max(ur.min(lr)) + ul.max(ll).min(ur.max(lr))) / 2;
            lr = ll;
        }
        let l = Side::new(ul, ll, ldy);
        let r = Side::new(ur, lr, rdy);
        let start = l.low >> 16;
        let stop = ceil(r.high);
        let a = ceil(l.high);
        let b = r.low >> 16;
        let direct = self.full == 255 && !close;
        for i in start.max(0)..stop.min(self.pixels.len() as i32) {
            let single = if stop == start + 1 && a > b {
                Some(ur - ul + lr - ll)
            } else if a <= b && i < a && a == start + 1 {
                Some(2 * a * ONE - ul - ll)
            } else if a <= b && i >= b && stop == b + 1 {
                Some(ur + lr - 2 * b * ONE)
            } else {
                None
            };
            let value = if let Some(area) = single {
                let alpha = (area >> 9) as u8;
                if direct { alpha } else { partial(alpha, self.full) }
            } else if a <= b && i < a && a == start + 2 && i == start {
                triangle(a * ONE - ONE - l.low, ldy)
            } else if a <= b && i >= b && stop == b + 2 && i == b + 1 {
                triangle(r.high - b * ONE - ONE, rdy)
            } else {
                self.full.saturating_sub(l.outside(i, true, self.full))
                    .saturating_sub(r.outside(i, false, self.full))
            };
            let dst = if direct || self.small { &mut self.pixels } else { &mut self.buffered };
            let pixel = &mut dst[i as usize];
            *pixel = pixel.saturating_add(value);
        }
    }
}

/// Returns a tightly packed A8 winding mask for closed line and quadratic contours.
/// Returns `None` for an open final contour, cubic curves, dimensions outside 1..=1024, or bounds
/// extending beyond the surface.
///
/// ```
/// use tiny_skia::{analytic_mask, PathBuilder, Rect};
/// # fn example() -> Option<()> {
/// let rect = Rect::from_xywh(0.25, 0.0, 1.5, 1.0)?;
/// let path = PathBuilder::from_rect(rect);
/// assert_eq!(analytic_mask(&path, 2, 1)?, [191, 191]);
/// # Some(())
/// # }
/// # assert!(example().is_some());
/// ```
pub fn analytic_mask(path: &Path, width: u32, height: u32) -> Option<Vec<u8>> {
    let bounds = path.bounds();
    if !(1..=1024).contains(&width) || !(1..=1024).contains(&height)
        || bounds.left() < 0.0 || bounds.top() < 0.0
        || bounds.right() > width as f32 || bounds.bottom() > height as f32 {
        return None;
    }
    let span = (bounds.right().ceil() - bounds.left().floor()) as u32;
    let rows = (bounds.bottom().ceil() - bounds.top().floor()) as u32;
    let small = span <= 32 && ((span + 3) & !3) * rows <= 1024;
    if !matches!(path.segments().last(), Some(PathSegment::Close)) {
        return None;
    }
    if small && span >= 3 && is_rectangle(path) {
        return Some(rectangle_mask(path, width, height));
    }
    let skip_intersections = path.points().len() > 2 * rows as usize;
    let edges = edges(path)?;
    if edges.len() >= 2 && convex(path) {
        return Some(convex_mask(edges, width, height, small));
    }
    let mut pending = edges.into_iter().peekable();
    let mut pixels = vec![0u8; (width * height) as usize];
    let mut buffered = vec![0u8; width as usize];
    let mut active: Vec<Edge> = Vec::new();
    let mut y = pending.peek().map_or(0, |e| e.top);
    let mut first = true;
    let limit = width as i32 * ONE;
    while y < height as i32 * ONE {
        let mut next = (y & -ONE) + ONE;
        let mut intersect = false;
        active.sort_by_key(|e| e.x);
        if !skip_intersections {
            intersect = active.windows(2).any(crossing);
        }
        let reorder = active.last().zip(pending.peek()).is_some_and(|(a, b)| a.x > b.x);
        while let Some(e) = pending.next_if(|e| e.top <= y) {
            let index = active.partition_point(|old| old.x <= e.x);
            active.insert(index, e);
            if !first {
                if reorder && index + 1 == active.len() {
                    let last = &active[index];
                    intersect |= pending.peek().is_some_and(|e| last.x + last.dx > e.x + e.dx);
                }
                intersect |= active[index.saturating_sub(1)..(index + 2).min(active.len())]
                    .windows(2).any(crossing);
            }
        }
        first = false;
        if intersect {
            next = y + QUARTER;
        }
        if let Some(e) = pending.peek() {
            next = next.min(e.top);
        }
        for e in &active {
            next = next.min(e.bottom);
        }
        if next - y == 3 * QUARTER {
            next = y + QUARTER;
        }
        let shift = match next - y { ONE => 0, QUARTER => 2, _ => 1 };
        let offset = (y >> 16) as usize * width as usize;
        let mut row = Row {
            pixels: &mut pixels[offset..offset + width as usize],
            buffered: &mut buffered,
            full: ((255 * (next - y) + ONE / 2) >> 16) as u8,
            small,
        };
        let mut winding = 0;
        let mut left = (0, 0, 0);
        let mut previous = 0;
        for i in 0..active.len() {
            let edge = &mut active[i];
            let x = edge.x;
            edge.x += edge.dx >> shift;
            if winding == 0 {
                left = (x.max(0), edge.x, edge.dy);
            }
            winding += edge.winding;
            if winding == 0 {
                let (right, dy) = (edge.x, edge.dy);
                let close = previous > (left.0.min(left.1) >> 16)
                    || active.get(i + 1).is_some_and(|e| right + ONE >= e.x - e.dx.abs());
                row.trapezoid(left.0, x.min(limit), left.1.max(0), right.min(limit), left.2, dy, close);
                previous = ceil(x.max(right));
            }
        }
        active.retain_mut(|e| e.bottom > next || e.next_segment());
        row.flush(next);
        y = next;
    }
    Some(pixels)
}

fn crossing(pair: &[Edge]) -> bool {
    pair[0].x + pair[0].dx > pair[1].x + pair[1].dx
}

impl Row<'_> {
    fn flush(&mut self, next: i32) {
        if !self.small && next % ONE == 0 {
            for (pixel, alpha) in self.pixels.iter_mut().zip(self.buffered.iter_mut()) {
                match *alpha {
                    0..=7 => (),
                    248..=255 => *pixel = 255,
                    a => *pixel = a + ((u16::from(*pixel) * u16::from(255 - a) + 127) / 255) as u8,
                }
                *alpha = 0;
            }
        }
    }

    fn vertical(&mut self, left: i32, right: i32, height: i32) {
        let dst = if height == ONE || self.small { &mut self.pixels } else { &mut self.buffered };
        for i in (left >> 16).max(0)..ceil(right).min(dst.len() as i32) {
            let width = right.min((i + 1) * ONE) - left.max(i * ONE);
            let alpha = ((mul(width, height) * 255 + ONE / 2) >> 16) as u8;
            dst[i as usize] = dst[i as usize].saturating_add(alpha);
        }
    }
}

fn convex(path: &Path) -> bool {
    if path.segments().filter(|s| matches!(s, PathSegment::MoveTo(_))).count() != 1 {
        return false;
    }
    let points = path.points();
    let mut vectors = points.iter().zip(points.iter().cycle().skip(1))
        .filter_map(|(&a, &b)| (a != b).then_some(b - a));
    let Some(first) = vectors.next() else { return false };
    let mut last = first;
    let mut direction = 0.0;
    let mut changes = (0, 0);
    let mut reversals = 0;
    for v in vectors.chain(core::iter::once(first)) {
        changes.0 += i32::from((last.x < 0.0) != (v.x < 0.0));
        changes.1 += i32::from((last.y < 0.0) != (v.y < 0.0));
        if changes.0 > 2 || changes.1 > 2 {
            return false;
        }
        let cross = last.cross(v);
        if cross == 0.0 {
            if last.dot(v) >= 0.0 {
                continue;
            }
            reversals += 1;
            if reversals > 2 {
                return false;
            }
        } else if direction != 0.0 && (direction < 0.0) != (cross < 0.0) {
            return false;
        } else {
            direction = cross;
        }
        last = v;
    }
    true
}

impl Edge {
    fn smooth(&self, next: &Edge) -> bool {
        if let Some(q) = self.quad.as_ref().filter(|q| q.remaining > 0) {
            q.x.delta.abs() >> 1 >= q.x.step.abs()
                && q.y.delta.abs() >> 1 >= q.y.step.abs()
                && (q.y.delta - q.y.step) >> q.shift >= ONE
        } else {
            next.dx.abs_diff(self.dx) <= ONE as u32 && next.bottom - next.top >= ONE
        }
    }

    fn advance_convex(&mut self, y: i32, pending: &mut IntoIter<Edge>) -> bool {
        if self.bottom > y {
            return true;
        }
        while self.bottom <= y {
            if let Some(q) = &self.quad {
                self.x = q.end_x;
            }
            if !self.next_segment() {
                let Some(edge) = pending.next() else { return false };
                *self = edge;
            }
        }
        self.x += mul(self.dx, y - self.top);
        true
    }
}

fn smooth(left: &Edge, right: &Edge, pending: &[Edge]) -> bool {
    let Some(a) = pending.first() else { return false };
    if left.bottom + ONE < right.bottom {
        left.smooth(a)
    } else if right.bottom + ONE < left.bottom {
        right.smooth(a)
    } else if let Some(b) = pending.get(1) {
        let (l, r) = if b.x < a.x { (b, a) } else { (a, b) };
        left.smooth(l) && right.smooth(r)
    } else {
        false
    }
}

fn convex_mask(edges: Vec<Edge>, width: u32, height: u32, small: bool) -> Vec<u8> {
    let mut pixels = vec![0u8; (width * height) as usize];
    let mut buffered = vec![0u8; width as usize];
    let mut pending = edges.into_iter();
    let mut left = pending.next().expect("convex scan requires two edges");
    let mut right = pending.next().expect("convex scan requires two edges");
    let mut y = left.top.max(right.top);
    left.x += mul(left.dx, y - left.top);
    right.x += mul(right.dx, y - right.top);
    let limit = width as i32 * ONE;
    let round = |x: i32| (x + ONE / 32) & -(ONE / 16);
    while y < height as i32 * ONE
        && left.advance_convex(y, &mut pending)
        && right.advance_convex(y, &mut pending)
    {
        if (left.x, left.dx) > (right.x, right.dx) {
            core::mem::swap(&mut left, &mut right);
        }
        let mut bottom = left.bottom.min(right.bottom);
        if smooth(&left, &right, pending.as_slice()) {
            bottom = ceil(bottom) * ONE;
        }
        left.x = left.x.max(0);
        right.x = right.x.min(limit);
        while y < bottom {
            let next = bottom.min((y & -ONE) + ONE);
            let h = next - y;
            let offset = (y >> 16) as usize * width as usize;
            let mut row = Row {
                pixels: &mut pixels[offset..offset + width as usize],
                buffered: &mut buffered,
                full: ((255 * h + ONE / 2) >> 16) as u8,
                small,
            };
            if left.dx == 0 && right.dx == 0 {
                row.vertical(left.x, right.x, h);
            } else {
                let l = (left.x + mul(left.dx, h)).max(0);
                let r = (right.x + mul(right.dx, h)).min(limit);
                row.trapezoid(round(left.x), round(right.x), round(l), round(r),
                              left.dy, right.dy, false);
                left.x = l;
                right.x = r;
            }
            row.flush(next);
            y = next;
        }
    }
    if y % ONE != 0 {
        let offset = (y >> 16) as usize * width as usize;
        Row { pixels: &mut pixels[offset..], buffered: &mut buffered, small, full: 0 }.flush(0);
    }
    pixels
}

fn is_rectangle(path: &Path) -> bool {
    let mut segments = path.segments();
    let Some(PathSegment::MoveTo(start)) = segments.next() else { return false };
    let mut prev = start;
    let mut corners = 0;
    let mut first = None;
    let mut last = None;
    while let Some(segment) = segments.next() {
        let p = match segment {
            PathSegment::LineTo(p) => p,
            PathSegment::Close if segments.next().is_none() => start,
            _ => return false,
        };
        if p == prev {
            continue;
        }
        let direction = if p.x == prev.x {
            (true, p.y > prev.y)
        } else if p.y == prev.y {
            (false, p.x > prev.x)
        } else {
            return false;
        };
        first.get_or_insert(direction);
        if let Some((vertical, positive)) = last {
            if vertical != direction.0 {
                corners += 1;
            } else if positive != direction.1 {
                return false;
            }
        }
        last = Some(direction);
        prev = p;
    }
    corners + usize::from(last != first) == 4
}

fn rectangle_mask(path: &Path, width: u32, height: u32) -> Vec<u8> {
    let rect = path.bounds();
    let coverage = |index: u32, start: f32, end: f32| {
        let index = index as f32;
        ((index + 1.0).min(end) - index.max(start)).max(0.0)
    };
    let mut mask = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let vertical = coverage(y, rect.top(), rect.bottom());
        for x in 0..width {
            let scaled = coverage(x, rect.left(), rect.right()) * vertical * 255.0;
            mask.push(match scaled as u8 {
                0..=7 => 0,
                248..=255 => 255,
                alpha => alpha,
            });
        }
    }
    mask
}
