{ lib
, rustPlatform
, makeWrapper
, coreutils
, ffmpeg
, gifski
, libnotify
, slurp
, wf-recorder
, wl-clipboard
, xdg-utils
,
}:
rustPlatform.buildRustPackage {
  pname = "screencast";
  version = "0.1.0";
  src = ./.;
  cargoLock.lockFile = ./Cargo.lock;
  nativeBuildInputs = [ makeWrapper ];
  postInstall = ''
    wrapProgram $out/bin/screencast --prefix PATH : ${
      lib.makeBinPath [
        coreutils
        ffmpeg
        gifski
        libnotify
        slurp
        wf-recorder
        wl-clipboard
        xdg-utils
      ]
    }
  '';
}
