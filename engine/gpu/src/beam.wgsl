// The beam's depth picture's ranges (gpu::looks `Beam`; looks.wgsl `beam_shadow_at`): for every block of `BLOCK`
// texels a side, the nearest and farthest depth stored in it and the blocks round it, so one read tells a place
// whether anything near it on the picture could shadow it at all. Stored depth is the near plane over the distance:
// the larger, the nearer; 0 is nothing drawn.

const BLOCK: u32 = 16u;

@group(0) @binding(0) var map: texture_depth_2d;
@group(0) @binding(1) var blocks_out: texture_storage_2d<rg32float, write>;

// Each block's own: x the nearest (largest stored), y the farthest (least stored).
@compute @workgroup_size(8, 8)
fn cs_blocks(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(blocks_out);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    var nearest = 0.0;
    var farthest = 3.0e38;
    for (var y = 0u; y < BLOCK; y = y + 1u) {
        for (var x = 0u; x < BLOCK; x = x + 1u) {
            let d = textureLoad(map, vec2<i32>(id.xy * BLOCK + vec2<u32>(x, y)), 0);
            nearest = max(nearest, d);
            farthest = min(farthest, d);
        }
    }
    textureStore(blocks_out, vec2<i32>(id.xy), vec4<f32>(nearest, farthest, 0.0, 0.0));
}

@group(0) @binding(2) var blocks_in: texture_2d<f32>;
@group(0) @binding(3) var ranges_out: texture_storage_2d<rg32float, write>;

// Each block's with the eight round it: every place in the block sees, within a block's width of it, nothing nearer
// or farther than these.
@compute @workgroup_size(8, 8)
fn cs_ranges(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(ranges_out);
    if id.x >= size.x || id.y >= size.y {
        return;
    }
    var nearest = 0.0;
    var farthest = 3.0e38;
    for (var dy = -1; dy <= 1; dy = dy + 1) {
        for (var dx = -1; dx <= 1; dx = dx + 1) {
            let at = clamp(vec2<i32>(id.xy) + vec2<i32>(dx, dy), vec2<i32>(0), vec2<i32>(size) - vec2<i32>(1));
            let b = textureLoad(blocks_in, at, 0).xy;
            nearest = max(nearest, b.x);
            farthest = min(farthest, b.y);
        }
    }
    textureStore(ranges_out, vec2<i32>(id.xy), vec4<f32>(nearest, farthest, 0.0, 0.0));
}
