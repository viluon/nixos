{ lib
, rustPlatform
, makeWrapper
, fzf
, openssh
, sops
, ssh-to-age
}:
rustPlatform.buildRustPackage {
  pname = "secretctl";
  version = "0.1.0";
  src = ./.;
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [ makeWrapper ];
  nativeCheckInputs = [
    fzf
    openssh
    sops
    ssh-to-age
  ];
  postInstall = ''
    wrapProgram $out/bin/secretctl \
      --prefix PATH : ${lib.makeBinPath [ fzf sops ssh-to-age ]} \
      --set-default SOPS_AGE_KEY_CMD "sudo ${lib.getExe ssh-to-age} -private-key -i /etc/ssh/ssh_host_ed25519_key"
  '';
}
