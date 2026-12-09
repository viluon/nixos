{ delib, host, lib, pkgs, unstable-pkgs, ... }:
delib.module {
  name = "editors.vscode";

  options = delib.singleEnableOption host.codingFeatured;

  home.ifEnabled = {
    home.file.".vscode/argv.json".source = ./argv.json;

    programs.vscode = {
      enable = true;
      package = unstable-pkgs.vscode;

      profiles.default = {
        userSettings = import ./vscode-settings.nix;

        extensions = pkgs.nix4vscode.forVscodeVersion (lib.versions.pad 3 unstable-pkgs.vscode.version) [
          "dbaeumer.vscode-eslint"
          "esbenp.prettier-vscode"
          "github.codespaces"
          "GitHub.copilot"
          "github.vscode-github-actions"
          "github.vscode-pull-request-github"
          "iliazeus.vscode-ansi"
          "jackmacwindows.craftos-pc"
          "jnoortheen.nix-ide"
          "mkhl.direnv"
          "ms-azuretools.vscode-docker"
          "ms-python.python"
          "ms-vscode-remote.remote-ssh"
          "ms-vscode.hexeditor"
          "ms-vsliveshare.vsliveshare"
          "rust-lang.rust-analyzer"
          "sheaf.groovylambda"
          "stkb.rewrap"
          "streetsidesoftware.code-spell-checker-british-english"
          "streetsidesoftware.code-spell-checker-czech"
          "streetsidesoftware.code-spell-checker"
          "tamasfe.even-better-toml"
          "timonwong.shellcheck"
          "v4run.transpose"
          "vue.volar"
          "wakatime.vscode-wakatime"
          "wayou.vscode-todo-highlight"
        ];
      };
    };
  };
}
