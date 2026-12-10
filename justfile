set shell := ["bash", "-euo", "pipefail", "-c"]

to-nom := "--log-format internal-json -v |& nom --json"

# list recipes
default:
    just --list

format:
    treefmt

check:
    nix flake check -L {{to-nom}}

build:
    nice -n 19 ionice -c 3 nom build -L .#nixosConfigurations.$(hostname).config.system.build.toplevel

[positional-arguments]
onboard device public-key *scopes:
    just _secretctl onboard "$@"

offboard:
    just _secretctl offboard

[positional-arguments]
secret scope name:
    just _secretctl edit "$@"

[positional-arguments]
add-secret scope name:
    just _secretctl add "$@"

remove-secret:
    just _secretctl remove

[positional-arguments]
_secretctl *args:
    #!/usr/bin/env bash
    set -euo pipefail
    exec {lock}<secrets
    flock "$lock"
    nix run .#secretctl -- "$@" {lock}<&-
    nix run .#secretctl -- check {lock}<&-
    git add -- secrets {lock}<&-

# build & apply on the next boot
boot:
    sudo nice -n 19 ionice -c 3 nixos-rebuild boot -L --flake . {{to-nom}}

diff: build
    nvd diff /run/booted-system result

# build & apply now and on the next boot
switch:
    sudo nice -n 19 ionice -c 3 nixos-rebuild switch -L --flake . {{to-nom}}

# build & apply but only for now
test:
    sudo nixos-rebuild test -L --flake $(pwd) {{to-nom}}

build-vm:
    nixos-rebuild build-vm -L --flake . {{to-nom}}

run-vm: build-vm
    result/bin/run-$(hostname)-vm

# recompress the disk image
optimise-disk:
    qemu-img convert -p -c -o compression_type=zstd -m 16 -O qcow2 $(hostname).qcow2 $(hostname).c.qcow2 && mv $(hostname).c.qcow2 $(hostname).qcow2
