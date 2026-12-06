{ fetchFromGitHub, lib, rustPlatform }:
rustPlatform.buildRustPackage {
  pname = "palettum";
  version = "0.6.1-unstable-2025-07-28";

  src = fetchFromGitHub {
    owner = "arrowpc";
    repo = "palettum";
    rev = "46a75935552925154d0da52625d5ce23a0f53e08";
    hash = "sha256-kUmulMce7PKVPWxtcWLf41TZ1KUPeo596E2NsLeAjO8=";
  };

  cargoHash = "sha256-c1Xx7U7OU9hcjHNEkFAJ1dYksZq0rL6QcSKGGXuUJYY=";
  cargoBuildFlags = [ "--package" "cli" ];
  cargoTestFlags = [ "--package" "cli" ];
  buildNoDefaultFeatures = true;

  meta = {
    description = "Recolour images with any palette";
    homepage = "https://github.com/arrowpc/palettum";
    license = lib.licenses.agpl3Only;
    mainProgram = "palettum";
  };
}
