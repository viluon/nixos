{ delib, inputs, ... }:
delib.module {
  name = "core.nixpkgs";

  nixos.always = { myconfig, ... }: {
    networking.hostName = myconfig.host.name;

    nixpkgs.config.allowUnfree = true;
    nixpkgs.overlays = [
      (import ../../../packages)
      (import ../../../packages/tune-rust.nix {
        inherit (inputs) rust-overlay;
        inherit (myconfig.host.cpu) target tune;
      })
    ];

    imports = [
      inputs.nix-index-database.nixosModules.nix-index
      { programs.nix-index-database.comma.enable = true; }
    ];
  };
}
