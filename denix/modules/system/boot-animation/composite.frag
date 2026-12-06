uniform sampler2D scene;
uniform vec2 size;
out vec4 colour;
const float EXPOSURE = 1.6;
const float EDGE_FADE = 0.06;
const float BLOOM_STRENGTH = 0.35;
const int BLOOM_LEVELS[3] = int[3](4, 5, 6);
void main() {
  vec2 uv = gl_FragCoord.xy / size;
  vec2 edgeDistance = min(uv, 1.0 - uv);
  float vignette = smoothstep(0.0, EDGE_FADE, min(edgeDistance.x, edgeDistance.y));
  vec3 bloom = vec3(0.0);
  for (int i = 0; i < 3; i++) bloom += sampleBSpline(scene, uv, BLOOM_LEVELS[i]).rgb / 3.0;
  vec3 light = vignette * (textureLod(scene, uv, 0.0).rgb + BLOOM_STRENGTH * bloom);
  float peak = max(max(light.r, light.g), max(light.b, 1e-6));
  vec3 tonemapped = light * (1.0 - exp(-EXPOSURE * peak)) / peak;
  colour = vec4(pow(tonemapped, vec3(1.0 / 2.2)), 1.0);
}
