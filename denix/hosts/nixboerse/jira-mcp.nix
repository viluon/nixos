{ config, inputs, lib, pkgs, ... }:
let
  owner = config.myconfig.constants.username;
  inherit (config.sops) placeholder secrets templates;
  workspace = inputs.uv2nix.lib.workspace.loadWorkspace { workspaceRoot = ./jira-mcp; };
  pythonSet = (pkgs.callPackage inputs.pyproject-nix.build.packages { python = pkgs.python3; }).overrideScope
    (workspace.mkPyprojectOverlay { sourcePreference = "wheel"; });
  venv = pythonSet.mkVirtualEnv "jira-mcp-env" workspace.deps.default;
in
{
  sops.secrets."nixboerse/jira-token" = { inherit owner; };

  sops.templates.ca-bundle = {
    inherit owner;
    file = pkgs.runCommand "ca-bundle-template" { } ''
      cat ${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt > $out
      echo ${lib.escapeShellArg placeholder."nixboerse/root-ca"} >> $out
    '';
  };

  environment.systemPackages = [
    (pkgs.writeShellApplication {
      name = "jira-mcp";
      text = ''
        JIRA_PERSONAL_TOKEN=$(<${secrets."nixboerse/jira-token".path})
        export JIRA_PERSONAL_TOKEN
        export JIRA_URL=https://exg-jira2.deutsche-boerse.de
        export SSL_CERT_FILE=${templates.ca-bundle.path}
        export REQUESTS_CA_BUNDLE=$SSL_CERT_FILE
        exec ${venv}/bin/mcp-atlassian "$@"
      '';
    })
  ];
}
