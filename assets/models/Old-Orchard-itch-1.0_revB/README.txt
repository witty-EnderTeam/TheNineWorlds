OLD ORCHARD   |   Animated Village Well   |   Ornuvio Interactive   |   1.0

START HERE
Open GLB/OrchardWell_LOD0.glb and play Draw_Water. Each GLB is self-contained.
For editing, Blender/OrchardWell.blend includes the full-detail mesh, packed
textures and a sound strip. Start playback at frame 0 with audio enabled.
The scene has no presentation stage, camera, environment, HDRI or music.

MOTION
One 10-second cycle at 60 fps. Frames 0 through 599, with a matching key at
600 for continuous looping. Rigid object animation, no armature or physics
plugin required. The pail returns full and the water surface is
opaque. Splashes and expanding rings are animated meshes, not a simulator.
The water in the pail is a separate disc. The crank and drum rotate together.

Frame     Event
0         Bucket at rest
22        Start lowering
138       Splash
207       Bucket submerged
242       Raise
330       Water dripping
475       Windlass stops, pail settles
600       Return to first pose

Use Audio/Draw_Water_10s.wav alongside GLB or FBX. Start the audio at the
start of the clip. Seven extra mono cues are provided for triggered playback
instead. Use either the synchronized track or the individual sounds.
The optional separate cues are Lower, Raise, Stop, Splash and three drips.
All audio is original 48 kHz / 24-bit PCM. The trailer song is excluded.

FORMATS
GLB and FBX each have three complete alternatives. Load one at a time.
LOD0    133,300 triangles    119 mesh objects    close shots
LOD1     50,648 triangles     83 mesh objects    mid distance
LOD2     17,102 triangles     58 mesh objects    distance
The windlass, pail, drops and ripples are animated in all three versions.
Set switching distances in your engine. Preserve object hierarchy, timing
and scale tracks. Avoid combining meshes during animation import. Some game
engines require conversion for object animation. No engine project included.
Units are metres in Blender, with ground at Z=0. The roof spans 3.75 m.
OBJ is a static pose with MTL, without the transient droplets and rings.
Keep Textures next to the FBX and OBJ directories after extracting.
If your importer ignores MTL PBR maps or emission, reconnect these manually.

SURFACES
Six tiling sets at 1024 x 1024 with base color (sRGB), roughness and normal
(non-color, OpenGL +Y). Use repeat wrapping. UVs overlap by design for tiling.
No unique lightmap unwrap. Other surfaces use material colors, including
brass trim, apple badges, foliage and the two emissive lanterns.
Use two-sided shading for the leaf cards. For illumination in a game add
point lights at the lanterns. Metallic and emission response vary by renderer.

Created in Blender using procedural modeling and AI-assisted development.
Refer to the applicable marketplace license for permitted uses.

❤️ A little note from the creator

I'm an independent game developer building Rivalstead in my spare time. If you enjoy this asset, a quick rating or a few words of feedback would mean a lot to me. I'd also love to see what you create with it!
