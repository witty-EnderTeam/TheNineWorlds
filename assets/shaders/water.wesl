@group(1) @binding(0)
var<uniform> water_time: f32;
@group(1) @binding(1)
var<uniform> water_params: vec4<f32>; // scale, speed, foam_threshold, foam_intensity

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal: vec3<f32>,
}

@vertex
fn vs_main(
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    out.world_pos = position;
    out.uv = uv * water_params.x;
    out.normal = normal;
    out.position = vec4<f32>(position, 1.0);
    return out;
}

fn wave_noise(uv: vec2<f32>, time: f32, scale: f32, speed: f32) -> f32 {
    let p = uv * scale + vec2<f32>(time * speed, time * speed * 0.7);
    let n1 = sin(p.x + sin(p.y * 2.3) * 0.5) * 0.5;
    let n2 = sin(p.y * 1.3 + cos(p.x * 3.1) * 0.3) * 0.3;
    let n3 = sin((p.x + p.y) * 0.5 + time * speed * 0.4) * 0.2;
    return n1 + n2 + n3;
}

@fragment
fn fs_main(@location(0) world_pos: vec3<f32>, @location(1) uv: vec2<f32>, @location(2) normal: vec3<f32>) -> @location(0) vec4<f32> {
    let time = water_time;
    let scale = water_params.x;
    let speed = water_params.y;
    let foam_threshold = water_params.z;
    let foam_intensity = water_params.w;

    let height = wave_noise(uv, time, scale, speed);
    let foam = smoothstep(foam_threshold, 1.0, height) * foam_intensity;

    let deep_color = vec3<f32>(0.02, 0.08, 0.18);
    let shallow_color = vec3<f32>(0.1, 0.25, 0.35);
    let foam_color = vec3<f32>(0.85, 0.9, 0.95);

    let depth_factor = smoothstep(-2.0, 2.0, world_pos.y);
    let base_color = mix(deep_color, shallow_color, depth_factor);
    let final_color = mix(base_color, foam_color, foam);

    let alpha = 0.85 + foam * 0.1;
    return vec4<f32>(final_color, alpha);
}