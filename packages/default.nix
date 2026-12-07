final: prev:
let
  callRustPackage = path: final.tuneRustPackage { optLevel = "s"; } (prev.callPackage path { });
in
{
  tuneRustPackage = _: package: package;

  linux-entra-sso = prev.callPackage ./linux-entra-sso.nix { };
  amd-epp-tool = callRustPackage ./amd-epp-tool.nix;
  kitty-cpu-tabs = callRustPackage ./kitty-cpu-tabs;
  starship-pr-ci = callRustPackage ./starship-pr-ci;
  git-diff-dispatch = callRustPackage ./git-diff-dispatch;
  palettum = callRustPackage ./palettum.nix;
}
