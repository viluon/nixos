{ delib, pkgs, ... }:
delib.module {
  name = "programs.entraSso";

  options = delib.singleEnableOption false;

  nixos.ifEnabled.programs.firefox.policies = {
    Preferences."xpinstall.signatures.required" = false;
    ExtensionSettings.${pkgs.linux-entra-sso.extensionId} = {
      default_area = "menupanel";
      installation_mode = "force_installed";
      install_url = "file://${pkgs.linux-entra-sso}/share/linux-entra-sso/linux-entra-sso.xpi";
      updates_disabled = true;
    };
  };
}
