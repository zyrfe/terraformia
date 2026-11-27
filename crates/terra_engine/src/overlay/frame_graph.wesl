// Frame-time graph for the debug overlay.
//
// One bar per frame, oldest on the left. Heights use a log scale so a 1 ms frame
// and a 100 ms stutter are both readable. Bars are green within the mean-frame
// budget, amber up to the worst-frame budget, and red beyond it. The two budgets
// are drawn as horizontal lines.

import bevy_ui_render::ui_vertex_output::UiVertexOutput;

@group(1) @binding(0) var<storage> values: array<f32>;

struct GraphConfig {
    min_log2: f32,
    max_log2: f32,
    mean_budget_ms: f32,
    worst_budget_ms: f32,
}
@group(1) @binding(1) var<uniform> config: GraphConfig;

fn height_of(ms: f32) -> f32 {
    let h = (log2(max(ms, 1e-6)) - config.min_log2) / (config.max_log2 - config.min_log2);
    return clamp(h, 0.0, 1.0);
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let n = arrayLength(&values);
    let i = min(u32(in.uv.x * f32(n)), n - 1u);
    let ms = values[i];
    // uv.y is 0 at the top of the node.
    let y = 1.0 - in.uv.y;
    let line_half_width = 1.0 / max(in.size.y, 1.0);

    if abs(y - height_of(config.worst_budget_ms)) <= line_half_width {
        return vec4(1.0, 0.35, 0.35, 0.9);
    }
    if abs(y - height_of(config.mean_budget_ms)) <= line_half_width {
        return vec4(1.0, 1.0, 1.0, 0.7);
    }
    if ms > 0.0 && y <= height_of(ms) {
        if ms > config.worst_budget_ms {
            return vec4(1.0, 0.2, 0.2, 1.0);
        }
        if ms > config.mean_budget_ms {
            return vec4(1.0, 0.78, 0.2, 1.0);
        }
        return vec4(0.3, 0.85, 0.4, 1.0);
    }
    return vec4(0.0, 0.0, 0.0, 0.35);
}
