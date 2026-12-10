final: prev:
let
  callRustPackage = path: final.tuneRustPackage { optLevel = "s"; } (prev.callPackage path { });

  repackElfFiles = { tool, root, disallowedReferences ? [ ] }: compress: package: package // final.runCommand package.name
    {
      nativeBuildInputs = [ tool ];
      disallowedReferences = [ package ] ++ disallowedReferences;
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
    find ${root} -type f -print0 | while IFS= read -r -d "" elf; do
      if isELF "$elf"; then
        ${compress}
      fi
    done
  '';
in
{
  tuneRustPackage = _: package: package;

  compressDebugSections = repackElfFiles { tool = final.binutils; root = "$out"; } ''
    objcopy --compress-debug-sections=zlib "$elf"
  '';

  # UPX hides store paths from the reference scanner
  upxExecutables = repackElfFiles { tool = final.upx; root = "$out/bin"; } ''
    mkdir -p $out/nix-support
    { grep -aoE "$NIX_STORE/[a-z0-9]{32}-" "$elf" || true; } >> $out/nix-support/upx-references
    upx -q "$elf"
  '';

  removeReferences = targets: repackElfFiles
    {
      tool = final.removeReferencesTo;
      root = "$out";
      disallowedReferences = targets;
    } ''
    remove-references-to ${final.lib.concatMapStringsSep " " (target: "-t ${target}") targets} "$elf"
  '';

  yt-dlp = prev.yt-dlp.override { jsRuntime = final.nodejs-slim; };

  linux-entra-sso = prev.callPackage ./linux-entra-sso.nix { };
  amd-epp-tool = callRustPackage ./amd-epp-tool.nix;
  screencast = callRustPackage ./screencast;
  kitty-cpu-tabs = callRustPackage ./kitty-cpu-tabs;
  secretctl = callRustPackage ./secretctl;
  starship-pr-ci = callRustPackage ./starship-pr-ci;
  git-diff-dispatch = callRustPackage ./git-diff-dispatch;
  palettum = callRustPackage ./palettum.nix;
}
