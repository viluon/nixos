{ pkgs }:
pkgs.runCommand "secrets" { nativeBuildInputs = [ pkgs.secretctl ]; } ''
  ln -s ${../secrets} secrets
  secretctl check
  touch "$out"
''
