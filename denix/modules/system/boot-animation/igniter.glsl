const vec3 IGNITER_POSITION = vec3(-0.03, -1.15, 0.46);
const float IGNITER_RADIUS = 0.07;
const float IGNITION_TIME = 0.25;
const float SPARK_HEAT = 400.0;
const float SPARK_DECAY = 70.0;

float measureSparkHeating(float t) {
  float since = t - IGNITION_TIME;
  return since >= 0.0 ? SPARK_HEAT * exp(-SPARK_DECAY * since) : 0.0;
}
