{ lib
, rustPlatform
, runCommand
, difftastic
, kitty
, difftArgs ? [ ]
}:
let
  kittyImagePlaceholder = "10EEEE";
  rowColumnDiacritics = runCommand "rowcolumn-diacritics" { } ''
    grep -o '^[0-9A-F]\+' ${kitty.src}/gen/rowcolumn-diacritics.txt >$out
  '';
in
rustPlatform.buildRustPackage {
  pname = "git-diff-dispatch";
  version = "0.1.0";
  src = ./.;
  cargoLock.lockFile = ./Cargo.lock;

  env = {
    DIFFT_COMMAND = lib.concatLines ([ (lib.getExe difftastic) ] ++ difftArgs);
    KITTY_IMAGE_PLACEHOLDER = kittyImagePlaceholder;
    ROW_COLUMN_DIACRITICS = rowColumnDiacritics;
  };

  passthru = { inherit kittyImagePlaceholder; };
  meta.mainProgram = "git-diff-dispatch";
}
