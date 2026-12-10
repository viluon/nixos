final: prev:
let
  callRustPackage = path: final.tuneRustPackage { optLevel = "s"; } (prev.callPackage path { });

  repack = nativeBuildInputs: disallowedReferences: script: package: package // final.runCommand package.name
    {
      inherit nativeBuildInputs;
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
    ${script}
  '';
in
{
  tuneRustPackage = _: package: package;

  removeReferences = targets: repack [ final.removeReferencesTo ] targets ''
    find $out -type f -print0 | xargs -0r remove-references-to ${final.lib.concatMapStringsSep " " (target: "-t ${target}") targets}
  '';

  removeDebugInfoReferences = repack [ final.binutils final.removeReferencesTo ] [ ] ''
    storePaths() { { grep -aoE "$NIX_STORE/[a-z0-9]{32}-" "$1" || true; } | sort -u; }
    find $out -type f -print0 | while IFS= read -r -d "" elf; do
      if isELF "$elf"; then
        objcopy --strip-debug "$elf" "$TMPDIR/stripped"
        for path in $(comm -23 <(storePaths "$elf") <(storePaths "$TMPDIR/stripped")); do
          remove-references-to -t "$path" "$elf"
        done
      fi
    done
  '';

  replaceDirectDependencies = args: (prev.replaceDirectDependencies args).overrideAttrs { allowSubstitutes = true; };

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
