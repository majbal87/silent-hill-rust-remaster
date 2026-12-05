
// ---- The original's facing rule (shared by scene.wgsl and item.wgsl; docs/notes/quad-facing.md) ----
//
// A mesh's face is drawn or left out whole. A quad is drawn, both its halves, when its first triangle (corners 0-1-2)
// faces the camera, or else its other one (2-1-3) does; a triangle when it faces it (Version 1's gfx/mesh.rs
// `faces_camera`, for every mesh it draws: rooms, models, characters and items alike). The card culls nothing for a
// mesh: each corner places its face's corners and tests the rule, and a face that fails is put off the screen by every
// one of its corners alike (the same test on the same numbers).

// The mesh's corners as the card holds them (resources.rs `Corner`, `CORNER_WORDS` words each), and each corner's face:
// its corners (a quad's 0, 1, 2, 3; a triangle's three and `NO_CORNER`).
@group(2) @binding(0) var<storage, read> face_corners: array<u32>;
@group(2) @binding(1) var<storage, read> faces: array<vec4<u32>>;

const CORNER_WORDS: u32 = 11u;
const CORNER_BONE: u32 = 9u;
const NO_CORNER: u32 = 0xffffffffu;

// Where a face's corners are left when the face is not drawn: past the right edge of the view, so the card drops it.
const OFF_SCREEN: vec4<f32> = vec4<f32>(2.0, 0.0, 0.5, 1.0);

// Corner `i` of the mesh: its place in the mesh (metres) and its bone.
fn face_corner_place(i: u32) -> vec3<f32> {
    let at = i * CORNER_WORDS;
    return vec3<f32>(bitcast<f32>(face_corners[at]), bitcast<f32>(face_corners[at + 1u]), bitcast<f32>(face_corners[at + 2u]));
}

fn face_corner_bone(i: u32) -> u32 {
    return face_corners[i * CORNER_WORDS + CORNER_BONE];
}

// Whether the triangle of clip places (x, y, w) a, b, c faces the camera: wound clockwise on the screen (y up), as the
// converted meshes keep the original's corner order. The determinant's sign is the triangle's winding on the screen
// when its corners lie before the camera, and which side of its plane the camera is on wherever they lie.
// A triangle with two corners at one place has no winding and faces neither way (docs/notes/quad-facing.md, Nov 21):
// the game keeps many triangles as quads with a corner repeated, and Version 1's test gives exactly no turn on that
// empty half (whole numbers; its exact corners too), where the determinant gives a rounding error of either sign.
fn faces_camera(a: vec3<f32>, b: vec3<f32>, c: vec3<f32>) -> bool {
    if all(a == b) || all(b == c) || all(c == a) {
        return false;
    }
    return determinant(mat3x3<f32>(a, b, c)) < 0.0;
}

// Whether a face is drawn, its corners' clip places (x, y, w) given (`quad`: four corners; else the first three).
fn face_drawn(p: array<vec3<f32>, 4>, quad: bool) -> bool {
    return faces_camera(p[0], p[1], p[2]) || (quad && faces_camera(p[2], p[1], p[3]));
}
