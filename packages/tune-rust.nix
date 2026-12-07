{ rust-overlay, target, tune }:
final: prev:
let
  rust-nightly = (prev.extend rust-overlay.overlays.default).rust-bin.selectLatestNightlyWith (toolchain: toolchain.minimal);
  rust-nightly-platform = final.makeRustPlatform {
    cargo = rust-nightly;
    rustc = rust-nightly;
    stdenv = final.stdenvAdapters.useMoldLinker final.stdenv;
  };
in
{
  tuneRustPackage = { optLevel }: package:
    (package.override { rustPlatform = rust-nightly-platform; }).overrideAttrs (old: {
      env = old.env or { } // {
        CARGO_PROFILE_RELEASE_OPT_LEVEL = optLevel;
        RUSTFLAGS = prev.lib.trim "${old.env.RUSTFLAGS or ""} -Ctarget-cpu=${target} -Ztune-cpu=${tune}";
      };
    });
}
