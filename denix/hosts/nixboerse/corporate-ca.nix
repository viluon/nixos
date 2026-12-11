{ config, lib, pkgs, ... }:
{
  sops.templates.ca-bundle = {
    owner = config.myconfig.constants.username;
    file = pkgs.runCommand "ca-bundle-template" { } ''
      cat ${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt > $out
      echo ${lib.escapeShellArg config.sops.placeholder."nixboerse/root-ca"} >> $out
    '';
  };
}
