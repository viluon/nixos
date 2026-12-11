{ lib
, rustPlatform
, makeWrapper
, age
, coreutils
, fzf
, sops
}:
let
  keyFile = "/var/lib/sops-nix/key.txt";
in
rustPlatform.buildRustPackage {
  pname = "secretctl";
  version = "0.1.0";
  src = ./.;
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ makeWrapper ];
  nativeCheckInputs = [
    age
    fzf
    sops
  ];
  postInstall = ''
    wrapProgram $out/bin/secretctl \
      --prefix PATH : ${lib.makeBinPath [ fzf sops ]} \
      --set-default SOPS_AGE_KEY_CMD "sudo ${lib.getExe' coreutils "cat"} ${keyFile}"
  '';
  passthru = { inherit keyFile; };
}
