import sys
import time
from pathlib import Path

import moderngl
import numpy as np
from PIL import Image

SHADERS = Path(__file__).parent

GRID = (128, 192, 128)
DOMAIN_WIDTH = 2.8
DOMAIN_FLOOR = -1.55
TIME_STEP = 1.0 / 100.0
DIFFUSION_SUBSTEPS = 4
MULTIGRID_LEVELS = 5
V_CYCLES = 2
SMOOTHING_SWEEPS = 2
COARSE_SWEEPS = 24
NOZZLE_SWEEPS = 4
RELAXATION = 1.15
WORKGROUP = 8

SIZE = 720
FPS = 50
REFRESH_RATE = 50
INTRO_DURATION = 2.0
LOOP_DURATION = 2.0
CROSSFADE_DURATION = 0.5
SUPERSAMPLING = 2

VERTEX = """
#version 430
in vec2 position;
void main() { gl_Position = vec4(position, 0.0, 1.0); }
"""


def read_shader(*names, header=""):
    return "#version 430\n" + header + "\n".join((SHADERS / name).read_text() for name in names)


def set_uniforms(program, **values):
    for name, value in values.items():
        if name in program:
            program[name].value = value


class FluidSimulation:
    def __init__(self, context):
        self.context = context
        self.cell_size = DOMAIN_WIDTH / GRID[0]
        self.origin = (-0.5 * DOMAIN_WIDTH, DOMAIN_FLOOR, -0.5 * GRID[2] * self.cell_size)
        self.face_grid = tuple(n + 1 for n in GRID)
        self.groups = self.count_groups(GRID)
        self.face_groups = self.count_groups(self.face_grid)
        programs = ("advect", "correct", "advect_velocity", "correct_velocity", "diffuse", "react", "curl", "confine", "forces", "divergence", "smooth", "residual", "restrict", "prolong", "project")
        self.programs = {name: self.compile_compute_shader(name) for name in programs}
        self.programs["integrate"] = self.compile_compute_shader("integrate", local_depth=1)
        self.velocity = [self.make_volume(self.face_grid) for _ in range(2)]
        self.velocity_forward, self.velocity_backward = (self.make_volume(self.face_grid) for _ in range(2))
        self.scalars = [self.make_volume(GRID) for _ in range(2)]
        self.forward, self.backward, self.vorticity, self.force, self.reaction = (self.make_volume(GRID) for _ in range(5))
        self.levels = []
        for level in range(MULTIGRID_LEVELS):
            size = tuple(n >> level for n in GRID)
            solution, right_hand_side, residual = (self.make_volume(size, components=1, dtype="f4") for _ in range(3))
            self.levels.append(dict(gridSize=size, cellSize=self.cell_size * 2**level, solution=solution, rhs=right_hand_side, residual=residual))
        self.pressure = self.levels[0]["solution"]
        self.divergence = self.levels[0]["rhs"]
        self.emission = context.texture(GRID[:2], 4, dtype="f4")
        self.emission.filter = (moderngl.LINEAR, moderngl.LINEAR)
        self.emission.repeat_x = self.emission.repeat_y = False
        self.time = 0.0

    def compile_compute_shader(self, name, local_depth=WORKGROUP):
        layout = f"layout(local_size_x = {WORKGROUP}, local_size_y = {WORKGROUP}, local_size_z = {local_depth}) in;\n"
        return self.context.compute_shader(read_shader("fluid.glsl", "igniter.glsl", f"{name}.comp", header=layout))

    @staticmethod
    def count_groups(size):
        return tuple(-(-n // WORKGROUP) for n in size)

    def make_volume(self, size, components=4, dtype="f2"):
        texture = self.context.texture3d(size, components, dtype=dtype)
        texture.write(np.zeros(size[::-1] + (components,), dtype=np.float16 if dtype == "f2" else np.float32))
        texture.filter = (moderngl.LINEAR, moderngl.LINEAR)
        texture.repeat_x = texture.repeat_y = texture.repeat_z = False
        return texture

    def dispatch(self, name, samplers=(), images=(), groups=None, **uniforms):
        program = self.programs[name]
        defaults = dict(gridSize=GRID, cellSize=self.cell_size, domainOrigin=self.origin, timeStep=TIME_STEP, time=self.time)
        set_uniforms(program, **(defaults | uniforms))
        for unit, texture in enumerate(samplers):
            texture.use(unit)
        for unit, texture in enumerate(images):
            texture.bind_to_image(unit, read=True, write=True)
        program.run(*(groups or self.groups))
        self.context.memory_barrier()

    def advect_scalars(self):
        self.dispatch("advect", (self.velocity[0], self.scalars[0]), (self.forward,), direction=1.0)
        self.dispatch("advect", (self.velocity[0], self.forward), (self.backward,), direction=-1.0)
        self.dispatch("correct", (self.velocity[0], self.scalars[0], self.forward, self.backward), (self.scalars[1],))

    def advect_velocity(self):
        forward, backward, groups = self.velocity_forward, self.velocity_backward, self.face_groups
        self.dispatch("advect_velocity", (self.velocity[0], self.velocity[0]), (forward,), groups, direction=1.0)
        self.dispatch("advect_velocity", (self.velocity[0], forward), (backward,), groups, direction=-1.0)
        self.dispatch("correct_velocity", (self.velocity[0], self.velocity[0], forward, backward), (self.velocity[1],), groups)

    def step(self):
        self.advect_scalars()
        self.advect_velocity()
        for _ in range(DIFFUSION_SUBSTEPS):
            self.dispatch("diffuse", (self.scalars[1],), (self.scalars[0],), timeStep=TIME_STEP / DIFFUSION_SUBSTEPS)
            self.scalars.reverse()
        self.dispatch("react", (self.scalars[1],), (self.scalars[0], self.reaction))
        self.dispatch("curl", (self.velocity[1],), (self.vorticity,))
        self.dispatch("confine", (self.vorticity, self.scalars[0]), (self.force,))
        self.dispatch("forces", (self.velocity[1], self.force), (self.velocity[0],), self.face_groups)
        self.dispatch("divergence", (self.velocity[0], self.reaction), (self.divergence,))
        for _ in range(V_CYCLES):
            self.run_v_cycle(0)
        # The coarse grids cannot represent the nozzle walls, so they only get resolved by fine sweeps afterwards.
        self.smooth(self.levels[0], NOZZLE_SWEEPS, nozzle_is_solid=True)
        self.dispatch("project", (self.velocity[0], self.pressure), (self.velocity[1],), self.face_groups)
        self.velocity.reverse()
        self.time += TIME_STEP

    def dispatch_on_level(self, name, level, samplers, images):
        self.dispatch(name, samplers, images, self.count_groups(level["gridSize"]), gridSize=level["gridSize"], cellSize=level["cellSize"])

    def smooth(self, level, sweeps, nozzle_is_solid=False):
        for iteration in range(2 * sweeps):
            self.dispatch(
                "smooth", (level["rhs"],), (level["solution"],), self.count_groups(level["gridSize"]),
                gridSize=level["gridSize"], cellSize=level["cellSize"], parity=iteration % 2, relaxation=RELAXATION,
                nozzleIsSolid=nozzle_is_solid,
            )

    def run_v_cycle(self, index):
        level = self.levels[index]
        if index == len(self.levels) - 1:
            self.smooth(level, COARSE_SWEEPS)
            return
        coarse = self.levels[index + 1]
        self.smooth(level, SMOOTHING_SWEEPS)
        self.dispatch_on_level("residual", level, (level["rhs"], level["solution"]), (level["residual"],))
        self.dispatch_on_level("restrict", coarse, (level["residual"],), (coarse["rhs"], coarse["solution"]))
        self.run_v_cycle(index + 1)
        self.dispatch_on_level("prolong", level, (coarse["solution"],), (level["solution"],))
        self.smooth(level, SMOOTHING_SWEEPS)

    def advance_to(self, target):
        while self.time < target - 0.5 * TIME_STEP:
            self.step()

    def integrate_emission(self):
        self.dispatch("integrate", (self.scalars[0], self.reaction), (self.emission,), self.groups[:2] + (1,))
        return np.frombuffer(self.emission.read(), dtype=np.float32).reshape(GRID[1], GRID[0], 4)


class Renderer:
    def __init__(self, context, simulation):
        self.context = context
        self.scene_size = SIZE * SUPERSAMPLING
        quad = context.buffer(np.array([-1, -1, 1, -1, -1, 1, 1, 1], dtype="f4"))
        self.passes = {
            "scene": self.build_pass(read_shader("bspline.glsl", "logo.glsl", "scene.frag"), quad),
            "composite": self.build_pass(read_shader("bspline.glsl", "composite.frag"), quad),
        }
        self.scene_texture, self.scene_buffer = self.make_target(self.scene_size)
        self.scene_texture.filter = (moderngl.LINEAR_MIPMAP_LINEAR, moderngl.LINEAR)
        self.output_texture, self.output_buffer = self.make_target(SIZE, dtype="f1")
        self.emission = simulation.emission
        set_uniforms(
            self.passes["scene"][0],
            resolution=(self.scene_size, self.scene_size),
            domainOrigin=simulation.origin[:2],
            domainSize=(DOMAIN_WIDTH, GRID[1] * simulation.cell_size),
            emission=0,
        )
        set_uniforms(self.passes["composite"][0], size=(SIZE, SIZE), scene=0)

    def build_pass(self, fragment_source, quad):
        program = self.context.program(vertex_shader=VERTEX, fragment_shader=fragment_source)
        return program, self.context.vertex_array(program, [(quad, "2f", "position")])

    def make_target(self, size, dtype="f2"):
        texture = self.context.texture((size, size), 4, dtype=dtype)
        texture.filter = (moderngl.LINEAR, moderngl.LINEAR)
        texture.repeat_x = texture.repeat_y = False
        return texture, self.context.framebuffer([texture])

    def draw(self, name, framebuffer, size, texture):
        texture.use(0)
        framebuffer.use()
        self.context.viewport = (0, 0, size, size)
        self.passes[name][1].render(moderngl.TRIANGLE_STRIP)

    def render(self, emission):
        self.emission.write(emission.astype(np.float32).tobytes())
        self.draw("scene", self.scene_buffer, self.scene_size, self.emission)
        self.scene_texture.build_mipmaps()
        self.draw("composite", self.output_buffer, SIZE, self.scene_texture)
        pixels = np.frombuffer(self.output_buffer.read(components=3), dtype=np.uint8)
        return Image.fromarray(pixels.reshape(SIZE, SIZE, 3)[::-1])


def measure_crossfade_weight(index, count, crossfade_count):
    ramp = np.clip((index - (count - crossfade_count) + 1) / crossfade_count, 0.0, 1.0)
    return ramp * ramp * (3.0 - 2.0 * ramp)


def main():
    out = Path(sys.argv[1])
    context = moderngl.create_standalone_context(backend="egl", require=430)
    simulation = FluidSimulation(context)
    renderer = Renderer(context, simulation)
    intro_count = round(INTRO_DURATION * FPS)
    loop_count = round(LOOP_DURATION * FPS)
    crossfade_count = round(CROSSFADE_DURATION * FPS)
    remembered = {}

    out.mkdir(parents=True, exist_ok=True)
    started = time.perf_counter()
    for frame in range(intro_count + loop_count):
        simulation.advance_to(frame / FPS)
        emission = simulation.integrate_emission()
        if frame < intro_count:
            if frame >= intro_count - crossfade_count:
                remembered[frame] = emission
            name = f"intro-{frame}.png"
        else:
            index = frame - intro_count
            weight = measure_crossfade_weight(index, loop_count, crossfade_count)
            if weight > 0.0:
                emission = (1.0 - weight) * emission + weight * remembered[frame - loop_count]
            name = f"loop-{index}.png"
        renderer.render(emission).save(out / name)
    context.finish()
    print(f"rendered {intro_count + loop_count} frames in {time.perf_counter() - started:.1f} s")
    (out / "frames.script").write_text(
        f"intro_count = {intro_count};\nloop_count = {loop_count};\nrefreshes_per_frame = {REFRESH_RATE / FPS};\n"
    )


if __name__ == "__main__":
    main()
