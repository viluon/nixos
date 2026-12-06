uniform ivec3 gridSize;
uniform float cellSize;
uniform vec3 domainOrigin;
uniform float timeStep;
uniform float time;

const float NOZZLE_RADIUS = 0.70;
const float NOZZLE_WALL = 0.05;
const float NOZZLE_EXIT_Y = -1.30;
const float INFLOW_SPEED = 4.0;
const float INFLOW_JITTER = 0.35;
const float VALVE_RAMP = 0.15;

vec3 locateCell(ivec3 cell) {
  return domainOrigin + (vec3(cell) + 0.5) * cellSize;
}

bool isInsideGrid(ivec3 cell) {
  return all(greaterThanEqual(cell, ivec3(0))) && all(lessThan(cell, gridSize));
}

bool isNozzle(ivec3 cell) {
  vec3 p = locateCell(cell);
  return p.y < NOZZLE_EXIT_Y && length(p.xz) < NOZZLE_RADIUS + NOZZLE_WALL;
}

float measureBoreFraction(vec3 p) {
  return smoothstep(NOZZLE_RADIUS, NOZZLE_RADIUS - 1.5 * cellSize,
                    length(p.xz));
}

vec3 computeSwirlWave(vec3 p, vec3 direction, float frequency, float speed,
                      float phase) {
  float angle = dot(p, normalize(direction)) * frequency + speed * time + phase;
  return cross(normalize(direction), vec3(0.3, 1.0, -0.2)) * sin(angle);
}

vec3 computeInflowVelocity(vec3 p) {
  float bore = measureBoreFraction(p);
  float valve = smoothstep(0.0, VALVE_RAMP, time);
  vec3 jitter = computeSwirlWave(p, vec3(1.0, 0.2, 0.3), 9.0, 23.0, 0.0) +
                computeSwirlWave(p, vec3(-0.4, 0.3, 1.0), 13.0, -31.0, 1.7) +
                computeSwirlWave(p, vec3(0.7, -0.5, -0.6), 17.0, 41.0, 4.1) +
                computeSwirlWave(p, vec3(0.2, 1.0, -0.8), 7.0, -17.0, 2.9);
  return valve * bore * INFLOW_SPEED *
         (vec3(0.0, 1.0, 0.0) + INFLOW_JITTER * 0.5 * jitter);
}

ivec3 clampCell(ivec3 cell) { return clamp(cell, ivec3(0), gridSize - 1); }

ivec3 pickAxis(int axis) {
  ivec3 unit = ivec3(0);
  unit[axis] = 1;
  return unit;
}

bool isFaceInsideGrid(ivec3 face, int axis) {
  return all(greaterThanEqual(face, ivec3(0))) &&
         all(lessThanEqual(face, gridSize - 1 + pickAxis(axis)));
}

bool isWallFace(ivec3 face, int axis) { return axis == 1 && face.y == 0; }

bool isBehindWall(ivec3 cell) { return cell.y < 0; }

vec3 locateFace(ivec3 face, int axis) {
  return locateCell(face) - 0.5 * cellSize * vec3(pickAxis(axis));
}

bool isNozzleFace(ivec3 face, int axis) {
  ivec3 below = face - pickAxis(axis);
  return (isInsideGrid(face) && isNozzle(face)) ||
         (isInsideGrid(below) && isNozzle(below));
}

// Velocity lives on a staggered grid: component c of texel f sits on the face
// between cells f - e_c and f.
float sampleVelocityComponent(sampler3D field, vec3 position, int axis) {
  vec3 shifted = position;
  shifted[axis] += 0.5;
  return texture(field, shifted / vec3(gridSize + 1))[axis];
}

vec3 sampleVelocity(sampler3D field, vec3 position) {
  return vec3(sampleVelocityComponent(field, position, 0),
              sampleVelocityComponent(field, position, 1),
              sampleVelocityComponent(field, position, 2));
}

vec3 fetchCentreVelocity(sampler3D field, ivec3 cell) {
  cell = clampCell(cell);
  return 0.5 * vec3(texelFetch(field, cell, 0).x +
                        texelFetch(field, cell + ivec3(1, 0, 0), 0).x,
                    texelFetch(field, cell, 0).y +
                        texelFetch(field, cell + ivec3(0, 1, 0), 0).y,
                    texelFetch(field, cell, 0).z +
                        texelFetch(field, cell + ivec3(0, 0, 1), 0).z);
}
