//! Performance statistics tracking and the toggleable F5 statistics HUD.

use std::collections::VecDeque;

use bevy::prelude::*;
use bevy_egui::{
    EguiContexts,
    egui::{
        self, Align2, Color32, CornerRadius, FontId, Id, Margin, Order, Pos2, RichText, Sense,
        Stroke, Vec2,
    },
};
use nw_core::{ChatState, GameSettings};

const WINDOW_SECS: f32 = 10.0;
const MAX_SAMPLES: usize = 5_000;
const MAX_FRAME_DT: f32 = 5.0;

/// Rolling frame-time samples used to calculate FPS and low-percentile metrics.
#[derive(Resource, Debug, Default)]
pub struct PerformanceStats {
    samples: VecDeque<(f32, f32)>,
    smoothed_dt: f32,
}

impl PerformanceStats {
    /// Records one frame. `now` and `delta` are both in seconds.
    pub fn record(&mut self, now: f32, delta: f32) {
        if !delta.is_finite() || delta <= 0.0 {
            return;
        }
        let dt = delta.min(MAX_FRAME_DT);
        if self.samples.is_empty() {
            self.smoothed_dt = dt;
        } else {
            let alpha = (dt / 0.25).clamp(0.02, 1.0);
            self.smoothed_dt += (dt - self.smoothed_dt) * alpha;
        }

        self.samples.push_back((now, dt));
        while self
            .samples
            .front()
            .is_some_and(|(timestamp, _)| now - *timestamp > WINDOW_SECS)
        {
            self.samples.pop_front();
        }
        while self.samples.len() > MAX_SAMPLES {
            self.samples.pop_front();
        }
    }

    /// Smoothed instantaneous FPS.
    pub fn current_fps(&self) -> f32 {
        if self.smoothed_dt > 0.0 {
            1.0 / self.smoothed_dt
        } else {
            0.0
        }
    }

    /// Average frame time across the rolling window, in milliseconds.
    pub fn average_frame_time_ms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let total: f32 = self.samples.iter().map(|(_, dt)| *dt).sum();
        total / self.samples.len() as f32 * 1_000.0
    }

    /// Average FPS across the rolling window.
    pub fn average_fps(&self) -> f32 {
        let average_ms = self.average_frame_time_ms();
        if average_ms > 0.0 {
            1_000.0 / average_ms
        } else {
            0.0
        }
    }

    /// Low FPS from the slowest frames in the window.
    /// `percentile` 0.99 gives the 1% low and 0.999 gives the 0.1% low.
    pub fn low_fps(&self, percentile: f32) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let mut frame_times: Vec<f32> = self.samples.iter().map(|(_, dt)| *dt).collect();
        frame_times.sort_by(f32::total_cmp);

        let percentile = percentile.clamp(0.0, 1.0);
        let slow_fraction = 1.0 - percentile as f64;
        let slow_count = ((frame_times.len() as f64 * slow_fraction).ceil() as usize)
            .max(1)
            .min(frame_times.len());
        let slowest = &frame_times[frame_times.len() - slow_count..];
        let average_slow_time = slowest.iter().sum::<f32>() / slow_count as f32;
        if average_slow_time > 0.0 {
            1.0 / average_slow_time
        } else {
            0.0
        }
    }

    /// Rolling-window samples as `(timestamp, frame_time)`.
    pub fn samples(&self) -> impl Iterator<Item = (f32, f32)> + '_ {
        self.samples.iter().copied()
    }

    pub fn sample_count(&self) -> usize {
        self.samples.len()
    }
}

/// Records frame timings for the performance HUD every frame.
pub fn record_frame_stats(time: Res<Time>, mut stats: ResMut<PerformanceStats>) {
    stats.record(time.elapsed_secs(), time.delta_secs());
}

/// F5 toggles the performance HUD unless chat input is open.
pub fn toggle_stats_hud(
    keys: Res<ButtonInput<KeyCode>>,
    chat: Res<ChatState>,
    mut settings: ResMut<GameSettings>,
) {
    if keys.just_pressed(KeyCode::F5) && !chat.open {
        settings.show_stats_hud = !settings.show_stats_hud;
        settings.save();
    }
}

/// Draws the F5 performance overlay: FPS, 1% / 0.1% lows, average frame time, and a graph.
pub fn stats_hud_ui(
    mut contexts: EguiContexts,
    settings: Res<GameSettings>,
    stats: Res<PerformanceStats>,
) -> Result {
    if !settings.show_stats_hud {
        return Ok(());
    }
    let context = contexts.ctx_mut()?;
    context.request_repaint();

    let panel_bg = Color32::from_rgba_premultiplied(8, 12, 19, 236);
    let card_bg = Color32::from_rgba_premultiplied(13, 19, 29, 235);
    let border = Color32::from_rgba_premultiplied(70, 130, 255, 130);
    let subtle = Color32::from_rgba_premultiplied(150, 190, 255, 34);
    let text = Color32::from_rgb(232, 240, 250);
    let muted = Color32::from_rgb(150, 166, 188);
    let accent = Color32::from_rgb(122, 176, 255);
    let cyan = Color32::from_rgb(154, 210, 255);

    egui::Area::new(Id::new("performance_stats_hud"))
        .anchor(Align2::RIGHT_TOP, [-14.0, 14.0])
        .order(Order::Foreground)
        .interactable(false)
        .show(context, |ui| {
            egui::Frame::new()
                .fill(panel_bg)
                .stroke(Stroke::new(1.0, border))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(12))
                .show(ui, |ui| {
                    ui.set_width(252.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("PERFORMANCE")
                                .font(FontId::monospace(11.0))
                                .color(accent)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new("F5 · HIDE")
                                    .font(FontId::monospace(9.5))
                                    .color(muted),
                            );
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("ROLLING 10s WINDOW")
                            .font(FontId::monospace(9.0))
                            .color(muted),
                    );
                    ui.add_space(6.0);

                    let fps = stats.current_fps();
                    let low_one = stats.low_fps(0.99);
                    let low_point_one = stats.low_fps(0.999);
                    let avg_ms = stats.average_frame_time_ms();
                    let avg_fps = stats.average_fps();

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{fps:.0}"))
                                .font(FontId::monospace(32.0))
                                .color(accent)
                                .strong(),
                        );
                        ui.vertical(|ui| {
                            ui.add_space(7.0);
                            ui.label(
                                RichText::new("FPS")
                                    .font(FontId::monospace(11.0))
                                    .color(text)
                                    .strong(),
                            );
                            ui.label(
                                RichText::new(format!("avg {avg_fps:.0} fps"))
                                    .font(FontId::monospace(9.5))
                                    .color(muted),
                            );
                        });
                    });

                    ui.add_space(6.0);
                    egui::Frame::new()
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0, subtle))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.set_width(232.0);
                            stat_row(ui, "1% LOW", &format!("{low_one:.1} fps"), cyan, muted);
                            stat_row(
                                ui,
                                "0.1% LOW",
                                &format!("{low_point_one:.1} fps"),
                                cyan,
                                muted,
                            );
                            stat_row(
                                ui,
                                "AVG FRAME TIME",
                                &format!("{avg_ms:.2} ms"),
                                text,
                                muted,
                            );
                        });

                    ui.add_space(6.0);
                    draw_frame_time_graph(ui, &stats, subtle, accent, muted);
                });
        });

    Ok(())
}

fn stat_row(
    ui: &mut egui::Ui,
    label: &str,
    value: &str,
    value_color: Color32,
    label_color: Color32,
) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(label)
                .font(FontId::monospace(10.0))
                .color(label_color),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(value)
                    .font(FontId::monospace(10.5))
                    .color(value_color)
                    .strong(),
            );
        });
    });
}

fn draw_frame_time_graph(
    ui: &mut egui::Ui,
    stats: &PerformanceStats,
    background_border: Color32,
    line_color: Color32,
    muted: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(252.0, 58.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), Color32::from_rgb(5, 8, 13));
    painter.rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, background_border),
        egui::StrokeKind::Inside,
    );

    let samples: Vec<f32> = stats.samples().map(|(_, dt)| dt).collect();
    let max_dt = samples
        .iter()
        .copied()
        .fold(1.0 / 240.0_f32, f32::max)
        .max(1.0 / 30.0);
    let inner = rect.shrink(4.0);

    // 16.7 ms (60 fps) and 33.3 ms (30 fps) reference lines when in range.
    for target_ms in [16.667_f32, 33.333] {
        let dt = target_ms / 1_000.0;
        if dt <= max_dt {
            let y = inner.bottom() - (dt / max_dt) * inner.height();
            painter.line_segment(
                [Pos2::new(inner.left(), y), Pos2::new(inner.right(), y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 190, 255, 24)),
            );
        }
    }

    if samples.len() >= 2 {
        let count = samples.len();
        let points: Vec<Pos2> = samples
            .iter()
            .enumerate()
            .map(|(index, dt)| {
                let x = inner.left() + (index as f32 / (count - 1) as f32) * inner.width();
                let y = inner.bottom() - ((*dt / max_dt).clamp(0.0, 1.0)) * inner.height();
                Pos2::new(x, y)
            })
            .collect();
        for pair in points.windows(2) {
            painter.line_segment([pair[0], pair[1]], Stroke::new(1.2, line_color));
        }
    } else {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "collecting samples…",
            FontId::monospace(9.0),
            muted,
        );
    }

    painter.text(
        Pos2::new(inner.left() + 2.0, inner.top() + 1.0),
        Align2::LEFT_TOP,
        format!("{:.0} ms", max_dt * 1_000.0),
        FontId::monospace(8.5),
        muted,
    );
}

#[cfg(test)]
mod tests {
    use super::PerformanceStats;

    #[test]
    fn low_fps_uses_slowest_frame_percentiles() {
        let mut stats = PerformanceStats::default();
        let mut now = 0.0;
        // 90 fast frames, 9 medium frames, 1 very slow frame.
        for _ in 0..90 {
            now += 1.0 / 120.0;
            stats.record(now, 1.0 / 120.0);
        }
        for _ in 0..9 {
            now += 1.0 / 60.0;
            stats.record(now, 1.0 / 60.0);
        }
        now += 0.1;
        stats.record(now, 0.1);

        assert!((stats.low_fps(0.99) - 10.0).abs() < 0.05);
        assert!((stats.low_fps(0.999) - 10.0).abs() < 0.05);
        assert!(stats.current_fps() > 10.0);
    }

    #[test]
    fn average_frame_time_and_window_aging_work() {
        let mut stats = PerformanceStats::default();
        stats.record(0.01, 0.02);
        stats.record(0.03, 0.02);
        assert!((stats.average_frame_time_ms() - 20.0).abs() < 0.001);
        assert_eq!(stats.sample_count(), 2);

        stats.record(11.0, 0.01);
        assert_eq!(stats.sample_count(), 1);
    }
}
