final: prev:
let
  callRustPackage = path: final.tuneRustPackage { optLevel = "s"; } (prev.callPackage path { });

  repackExecutables = tool: compress: package: package // final.runCommand package.name
    {
      nativeBuildInputs = [ tool ];
      disallowedReferences = [ package ];
      inherit (package) meta;
    } ''
    cp -a ${package} $out
    chmod -R u+w $out
    old=$(basename ${package} | cut -c1-32)
    new=$(basename $out | cut -c1-32)
    { grep -rlZF $old $out || true; } | xargs -0r sed -i "s/$old/$new/g"
    find $out -type l -lname "*$old*" | while read -r link; do
      ln -sfn "$(readlink "$link" | sed "s/$old/$new/g")" "$link"
    done
    for bin in $out/bin/*; do
      if [ ! -L "$bin" ] && isELF "$bin"; then
        ${compress}
      fi
    done
  '';
in
{
  tuneRustPackage = _: package: package;

  compressDebugSections = repackExecutables final.binutils ''
    objcopy --compress-debug-sections=zlib "$bin"
  '';

  # UPX hides store paths from the reference scanner
  upxExecutables = repackExecutables final.upx ''
    mkdir -p $out/nix-support
    { grep -aoE "$NIX_STORE/[a-z0-9]{32}-" "$bin" || true; } >> $out/nix-support/upx-references
    upx -q "$bin"
  '';

  linux-entra-sso = prev.callPackage ./linux-entra-sso.nix { };
  amd-epp-tool = callRustPackage ./amd-epp-tool.nix;
  screencast = callRustPackage ./screencast;
  kitty-cpu-tabs = callRustPackage ./kitty-cpu-tabs;
  secretctl = callRustPackage ./secretctl;
  starship-pr-ci = callRustPackage ./starship-pr-ci;
  git-diff-dispatch = callRustPackage ./git-diff-dispatch;
  palettum = callRustPackage ./palettum.nix;
}
