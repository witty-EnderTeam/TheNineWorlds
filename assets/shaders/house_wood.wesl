import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@fragment
fn fragment(
    vertex_output: VertexOutput,
    @builtin(front_facing) is_front: bool,
) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(vertex_output, is_front);
    let uv = vertex_output.uv;

    let broad_grain = sin(uv.y * 54.0 + sin(uv.x * 11.0) * 3.2);
    let fine_grain = sin(uv.y * 210.0 + sin(uv.x * 37.0) * 1.4);
    let knots = sin(uv.x * 19.0 + sin(uv.y * 9.0) * 2.0);
    let grain = clamp(0.52 + broad_grain * 0.22 + fine_grain * 0.07 + knots * 0.06, 0.0, 1.0);

    let dark_wood = vec3<f32>(0.12, 0.045, 0.018);
    let light_wood = vec3<f32>(0.48, 0.22, 0.075);
    pbr_input.material.base_color = vec4<f32>(mix(dark_wood, light_wood, grain), 1.0);
    pbr_input.material.perceptual_roughness = 0.82;

    var output: FragmentOutput;
    output.color = apply_pbr_lighting(pbr_input);
    output.color = main_pass_post_lighting_processing(pbr_input, output.color);
    return output;
}
