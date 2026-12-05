// The window's note over the finished picture (overlay.rs): a sprite of the window's own pixels, its colours the
// screen's values with the opacity already in them (premultiplied), laid over the output where the note is.

struct Place {
    // The note's left, top, width and height in the output's pixels.
    rect: vec4<f32>,
    // The output's width and height.
    out: vec4<f32>,
};

@group(0) @binding(0) var sprite: texture_2d<f32>;
@group(0) @binding(1) var<uniform> place: Place;

// Whether the output takes light (a floating-point or an sRGB one) or the screen's values as they are.
override IN_LIGHT: bool = true;

@vertex
fn vs_overlay(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    // Two triangles over the rectangle.
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let at = place.rect.xy + corner[i] * place.rect.zw;
    return vec4<f32>(at.x / place.out.x * 2.0 - 1.0, 1.0 - at.y / place.out.y * 2.0, 0.0, 1.0);
}

fn linear_of(c: vec3<f32>) -> vec3<f32> {
    let a = max(c, vec3<f32>(0.0));
    return select(pow((a + 0.055) / 1.055, vec3<f32>(2.4)), a / 12.92, a <= vec3<f32>(0.04045));
}

// The sprite's colour over the output's pixel `at`.
fn over(at: vec4<f32>) -> vec4<f32> {
    let p = vec2<i32>(floor(at.xy - place.rect.xy));
    let s = textureLoad(sprite, p, 0);
    if s.a <= 0.0 {
        return vec4<f32>(0.0);
    }
    // The values the screen shows, then, in light, the opacity again (the output is blended over).
    let shown = clamp(s.rgb / s.a, vec3<f32>(0.0), vec3<f32>(1.0));
    var c = shown;
    if IN_LIGHT {
        c = linear_of(shown);
    }
    return vec4<f32>(c * s.a, s.a);
}

@fragment
fn fs_overlay(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return over(at);
}

// The readout's draw in a pass that writes a second picture beside the output (overlay.rs `make_beside`): the same
// colour on the output; the picture beside is left as it is (the program writes none of its values).
struct Beside {
    @location(0) colour: vec4<f32>,
    @location(1) beside: vec4<f32>,
};

@fragment
fn fs_overlay_beside(@builtin(position) at: vec4<f32>) -> Beside {
    return Beside(over(at), vec4<f32>(0.0));
}
