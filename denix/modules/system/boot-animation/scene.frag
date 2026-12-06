uniform vec2 resolution;
uniform sampler2D emission;
uniform vec2 domainOrigin;
uniform vec2 domainSize;

out vec4 fragColour;

const float VIEW_RADIUS = 1.12;

void main() {
  float pixel = 2.0 * VIEW_RADIUS / resolution.y;
  vec2 p = (gl_FragCoord.xy - 0.5 * resolution) * pixel;
  float opening = computeOpening(p, pixel);
  if (opening <= 0.0) {
    fragColour = vec4(0.0, 0.0, 0.0, 1.0);
    return;
  }
  vec3 flame = sampleBSpline(emission, (p - domainOrigin) / domainSize, 0).rgb;
  fragColour = vec4(opening * flame, 1.0);
}
