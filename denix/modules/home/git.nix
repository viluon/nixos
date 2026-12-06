{ delib
, lib
, pkgs
, ...
}:
let
  difftOptions.override = "*.mill:Scala";
  diffDispatch = pkgs.writeShellApplication {
    name = "git-diff-dispatch";
    runtimeInputs = [
      pkgs.coreutils
      pkgs.difftastic
      pkgs.file
      pkgs.imagemagick
      pkgs.kitty
      pkgs.perl
    ];
    text = ''
      difft_options=(${lib.escapeShellArgs (lib.cli.toCommandLineGNU { } difftOptions)})
      ${builtins.readFile ./git-diff-dispatch.sh}
    '';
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
        # less escapes the private-use kitty image placeholder unless told it is printable.
        core.pager = "LESSUTFCHARDEF=10EEEE:p less";
        diff.external = lib.getExe diffDispatch;
        push.autoSetupRemote = true;
      };
      signing.signByDefault = true;
    };

    programs.mergiraf = {
      enable = true;
      enableGitIntegration = true;
    };
  };
}
