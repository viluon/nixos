const float PI = 3.14159265;
const float HOLE_PITCH = 0.034;
const float HOLE_RADIUS = 0.013;

const vec2 LAMBDA[9] = vec2[9](
    vec2(-0.39100, -0.02165), vec2(0.09778, -0.86835), vec2(-0.12685, -0.87045),
    vec2(-0.25734, -0.64298), vec2(-0.38877, -0.86924),
    vec2(-0.50037, -0.86919), vec2(-0.55754, -0.77044),
    vec2(-0.37030, -0.44848), vec2(-0.50321, -0.21717));

float measureLambdaDistance(vec2 p) {
  float nearest = 1e9;
  bool inside = false;
  for (int i = 0, j = 8; i < 9; j = i++) {
    vec2 a = LAMBDA[j], edge = LAMBDA[i] - a, offset = p - a;
    vec2 away =
        offset - edge * clamp(dot(offset, edge) / dot(edge, edge), 0.0, 1.0);
    nearest = min(nearest, dot(away, away));
    if ((a.y > p.y) != (LAMBDA[i].y > p.y) &&
        p.x < a.x + offset.y * edge.x / edge.y) {
      inside = !inside;
    }
  }
  return inside ? -sqrt(nearest) : sqrt(nearest);
}

float measureLogoDistance(vec2 p) {
  float distance = 1e9;
  for (int k = 0; k < 6; k++) {
    float angle = float(k) * PI / 3.0;
    distance =
        min(distance,
            measureLambdaDistance(
                mat2(cos(angle), sin(angle), -sin(angle), cos(angle)) * p));
  }
  return distance;
}

vec2 findNearestHoleCentre(vec2 p) {
  vec2 cell = vec2(1.0, sqrt(3.0)) * HOLE_PITCH;
  vec2 a = mod(p, cell) - 0.5 * cell;
  vec2 b = mod(p - 0.5 * cell, cell) - 0.5 * cell;
  return dot(a, a) < dot(b, b) ? p - a : p - b;
}

float computeOpening(vec2 p, float pixel) {
  vec2 centre = findNearestHoleCentre(p);
  float hole =
      smoothstep(0.7 * pixel, -0.7 * pixel, length(p - centre) - HOLE_RADIUS);
  return measureLogoDistance(centre) < -0.25 * HOLE_RADIUS ? hole : 0.0;
}
