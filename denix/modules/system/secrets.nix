{ delib, inputs, lib, ... }:
delib.module {
  name = "system.secrets";

  nixos.always =
    { myconfig, ... }:
    let
      secretRoot = ../../../secrets;
      registry = lib.importJSON (secretRoot + "/recipients.json");
      device = registry.devices.${myconfig.host.name} or { scopes = [ ]; };
      scopeSecrets = scope:
        lib.mapAttrsToList
          (file: _: {
            name = "${scope}/${lib.removeSuffix ".bin" file}";
            value = {
              sopsFile = secretRoot + "/${scope}/${file}";
              format = "binary";
            };
          })
          (builtins.readDir (secretRoot + "/${scope}"));
      populatedScopes = lib.filter (scope: builtins.pathExists (secretRoot + "/${scope}")) device.scopes;
      secrets = builtins.listToAttrs (lib.concatMap scopeSecrets populatedScopes);
    in
    {
      imports = [
        inputs.sops-nix.nixosModules.sops
        ({ pkgs, ... }:
          let
            inherit (pkgs.secretctl) keyFile;
          in
          {
            sops = {
              age = {
                inherit keyFile;
                sshKeyPaths = [ ];
              };
              gnupg.sshKeyPaths = [ ];
              inherit secrets;
            };
            systemd.services.sops-age-keygen = {
              wantedBy = [ "multi-user.target" ];
              unitConfig.ConditionPathExists = "!${keyFile}";
              serviceConfig.Type = "oneshot";
              script = ''
                mkdir -p ${dirOf keyFile}
                ${lib.getExe' pkgs.age "age-keygen"} -pq -o ${keyFile}
              '';
            };
            virtualisation.vmVariant.system.activationScripts.setupSecrets = lib.mkForce "";
          })
      ];
    };
}
