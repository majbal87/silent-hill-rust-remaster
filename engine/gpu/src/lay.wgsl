// Pictures laid on a finished picture (lay.rs): each texel for texel (nearest) onto its rectangle of the output, under
// the screen's fade (its level taken from or added to the values the screen shows).

struct Place {
    // The rectangle's left, top, width and height in the output's pixels.
    rect: vec4<f32>,
    // The output's width and height, the picture's width and height.
    sizes: vec4<f32>,
    // The fade: its level (0 to 1 of the screen's values), 1 for a fade to white, 0 to black.
    fade: vec4<f32>,
};

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> place: Place;

// Whether the output takes light (a floating-point one) or the screen's values as they are.
override IN_LIGHT: bool = true;

@vertex
fn vs_lay(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let corner = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0),
    );
    let at = place.rect.xy + corner[i] * place.rect.zw;
    return vec4<f32>(at.x / place.sizes.x * 2.0 - 1.0, 1.0 - at.y / place.sizes.y * 2.0, 0.0, 1.0);
}

fn linear_of(c: vec3<f32>) -> vec3<f32> {
    let a = max(c, vec3<f32>(0.0));
    return select(pow((a + 0.055) / 1.055, vec3<f32>(2.4)), a / 12.92, a <= vec3<f32>(0.04045));
}

fn shown_of(c: vec3<f32>) -> vec3<f32> {
    let a = max(c, vec3<f32>(0.0));
    return select(1.055 * pow(a, vec3<f32>(1.0 / 2.4)) - 0.055, a * 12.92, a <= vec3<f32>(0.0031308));
}

@fragment
fn fs_lay(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = place.sizes.zw;
    let p = clamp(vec2<i32>(floor((at.xy - place.rect.xy) / place.rect.zw * size)), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
    var c = textureLoad(picture, p, 0).rgb;
    if place.fade.x > 0.0 {
        var shown = c;
        if IN_LIGHT {
            shown = shown_of(c);
        }
        if place.fade.y > 0.5 {
            shown = max(shown, min(shown + place.fade.x, vec3<f32>(1.0)));
        } else {
            shown = max(shown - place.fade.x, vec3<f32>(0.0));
        }
        c = shown;
        if IN_LIGHT {
            c = linear_of(shown);
        }
    }
    return vec4<f32>(c, 1.0);
}
