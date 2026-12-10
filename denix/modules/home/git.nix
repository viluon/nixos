{ delib
, lib
, pkgs
, ...
}:
let
  difftOptions.override = "*.mill:Scala";
  diffDispatch = pkgs.git-diff-dispatch.override {
    difftArgs = lib.cli.toCommandLineGNU { } difftOptions;
  };
in
delib.module {
  name = "home.git";

  home.always = {
    programs.difftastic = {
      enable = true;
      git = {
        enable = true;
        mode = "difftool";
      };
      options = difftOptions;
    };

    programs.git = {
      enable = true;
      lfs.enable = true;
      settings = {
        core.pager = "LESSUTFCHARDEF=${diffDispatch.kittyImagePlaceholder}:p less";
        diff.external = lib.getExe diffDispatch;
        push.autoSetupRemote = true;
      };
      signing.signByDefault = true;
    };

    programs.mergiraf = {
      enable = true;
      enableGitIntegration = true;
      package = pkgs.upxExecutables pkgs.mergiraf;
    };
  };
}
