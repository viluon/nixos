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

secrets-init:
    nix run .#secretctl -- init

onboard device public-key *scopes:
    nix run .#secretctl -- onboard "{{device}}" "{{public-key}}" {{scopes}}

offboard:
    nix run .#secretctl -- offboard

secret scope name:
    nix run .#secretctl -- edit "{{scope}}" "{{name}}"

remove-secret:
    nix run .#secretctl -- remove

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
