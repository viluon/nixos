vec4 sampleBSpline(sampler2D image, vec2 uv, int level) {
  vec2 size = vec2(textureSize(image, level));
  vec2 coordinate = uv * size - 0.5;
  vec2 base = floor(coordinate);
  vec2 f = coordinate - base;
  vec2 w0 = (1.0 - f) * (1.0 - f) * (1.0 - f) / 6.0;
  vec2 w1 = (4.0 - 6.0 * f * f + 3.0 * f * f * f) / 6.0;
  vec2 w3 = f * f * f / 6.0;
  vec2 w2 = 1.0 - w0 - w1 - w3;
  vec2 g0 = w0 + w1, g1 = w2 + w3;
  vec2 low = (base - 0.5 + w1 / g0) / size;
  vec2 high = (base + 1.5 + w3 / g1) / size;
  return g0.y * (g0.x * textureLod(image, vec2(low.x, low.y), float(level)) +
                 g1.x * textureLod(image, vec2(high.x, low.y), float(level))) +
         g1.y * (g0.x * textureLod(image, vec2(low.x, high.y), float(level)) +
                 g1.x * textureLod(image, vec2(high.x, high.y), float(level)));
}
